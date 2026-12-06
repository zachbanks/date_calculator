//! Alert scheduling: which alerts an entry should have, keeping them in
//! step with edits, rolling yearly entries forward, and the tick that
//! sends what is due.

use crate::model::{Alert, AlertStatus, Channel, Effective, Entry, EntryState, Settings};
use crate::sender::{Message, SendOutcome};
use crate::store::{Store, StoreResult};
use crate::view::{occurrence_end, when_home, when_original};
use chrono::{DateTime, Duration, Utc};
use datekit_core::alert::{AlertOffset, fire_time};

/// An alert sent more than this after its fire time is tagged "(late)".
pub const LATE_AFTER: Duration = Duration::minutes(5);
/// An alert first seen more than this after its fire time is missed.
pub const MISSED_AFTER: Duration = Duration::hours(24);
/// Total time a failing alert keeps being retried.
pub const RETRY_FOR: Duration = Duration::hours(1);
/// Trashed entries are purged after this.
pub const TRASH_KEEP: Duration = Duration::days(30);

/// One alert an entry should have for its current occurrence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Planned {
    pub offset: AlertOffset,
    pub channel: Channel,
    pub fire_at: DateTime<Utc>,
}

/// The alerts `entry` should have for its current occurrence.
pub fn plan(entry: &Entry, effective: &Effective, settings: &Settings) -> Vec<Planned> {
    let target = entry.target();
    let mut planned = Vec::new();
    for &offset in &effective.offsets {
        let fire_at = fire_time(&target, offset, settings.home_zone, settings.alert_time);
        for &channel in &effective.channels {
            planned.push(Planned {
                offset,
                channel,
                fire_at,
            });
        }
    }
    planned.sort_by_key(|p| (p.fire_at, p.channel));
    planned
}

/// The status a newly planned alert starts in.
pub fn initial_status(fire_at: DateTime<Utc>, now: DateTime<Utc>) -> AlertStatus {
    if fire_at > now {
        AlertStatus::Pending
    } else {
        AlertStatus::Skipped
    }
}

/// Brings an active entry's stored alerts in line with its plan.
///
/// - Sent and missed alerts are history and always kept.
/// - Alerts that still match the plan exactly are kept as they are, so a
///   retrying or failed alert isn't reset by an unrelated edit.
/// - Everything else for the current occurrence is replaced. A new alert
///   whose fire time has passed is skipped, never fired, and isn't added
///   at all when the same offset and channel was already sent.
pub fn sync_alerts(
    store: &Store,
    entry: &Entry,
    effective: &Effective,
    settings: &Settings,
    now: DateTime<Utc>,
) -> StoreResult<()> {
    let existing: Vec<Alert> = store
        .alerts_for(entry.id)?
        .into_iter()
        .filter(|a| a.occurrence == entry.occurrence)
        .collect();
    let planned = if entry.state == EntryState::Active {
        plan(entry, effective, settings)
    } else {
        Vec::new()
    };

    let matches = |a: &Alert, p: &Planned| {
        a.offset == p.offset && a.channel == p.channel && a.fire_at == p.fire_at
    };
    let mut kept = Vec::new();
    for alert in existing {
        if alert.status.is_history() || planned.iter().any(|p| matches(&alert, p)) {
            kept.push(alert);
        } else {
            store.delete_alert(alert.id)?;
        }
    }

    for p in planned {
        if kept.iter().any(|a| matches(a, &p)) {
            continue;
        }
        let status = initial_status(p.fire_at, now);
        let already_sent = kept
            .iter()
            .any(|a| a.offset == p.offset && a.channel == p.channel && a.status.is_history());
        if status == AlertStatus::Skipped && already_sent {
            continue;
        }
        store.insert_alert(&Alert {
            id: 0,
            entry_id: entry.id,
            occurrence: entry.occurrence,
            offset: p.offset,
            channel: p.channel,
            fire_at: p.fire_at,
            status,
            attempts: 0,
            next_try_at: None,
            late: false,
            last_error: None,
            sent_at: None,
        })?;
    }
    Ok(())
}

/// Moves a yearly entry to its first occurrence that isn't over yet.
/// Returns whether the occurrence changed.
pub fn advance_occurrence(entry: &mut Entry, settings: &Settings, now: DateTime<Utc>) -> bool {
    let start = entry.occurrence;
    // Bounded so a far-past date can't loop forever.
    while occurrence_end(&entry.target(), settings.home_zone) <= now && entry.occurrence < 10_000 {
        entry.occurrence += 1;
    }
    entry.occurrence != start
}

/// The push text for an alert.
pub fn message(
    entry: &Entry,
    effective: &Effective,
    alert: &Alert,
    settings: &Settings,
    public_url: &str,
) -> Message {
    let target = entry.target();
    let mut title = if alert.offset.is_zero() {
        if entry.has_time {
            format!("{} is now", entry.title)
        } else {
            format!("{} is today", entry.title)
        }
    } else {
        format!("{}: {}", entry.title, alert.offset.describe())
    };
    if alert.late {
        title.push_str(" (late)");
    }
    let mut body = when_home(&target, settings.home_zone);
    if let Some(original) = when_original(&target, settings.home_zone) {
        body.push_str(&format!(" ({original})"));
    }
    Message {
        title,
        body,
        open_url: format!("{public_url}/entries/{}", entry.id),
        extra_url: entry.urls.first().cloned(),
        high_priority: effective.priority.is_high_for(alert.offset),
    }
}

/// Wait after the `attempt`-th failed try: 1, 2, 4, 8, then 15 minutes.
fn backoff(attempt: u32) -> Duration {
    let minutes = 1i64 << attempt.saturating_sub(1).min(4);
    Duration::minutes(minutes.min(15))
}

/// Total waiting after `attempts` failed tries.
fn waited(attempts: u32) -> Duration {
    (1..=attempts).map(backoff).sum()
}

/// What the tick should do with a due alert before sending.
pub enum Due {
    /// Too old to send.
    Missed,
    /// Send it; `late` is whether to tag it.
    Send { late: bool },
}

pub fn classify(alert: &Alert, now: DateTime<Utc>) -> Due {
    if alert.attempts > 0 {
        return Due::Send { late: alert.late };
    }
    let behind = now - alert.fire_at;
    if behind > MISSED_AFTER {
        Due::Missed
    } else {
        Due::Send {
            late: behind > LATE_AFTER,
        }
    }
}

/// Records a send outcome on the alert.
pub fn record_outcome(alert: &mut Alert, outcome: SendOutcome, now: DateTime<Utc>) {
    match outcome {
        SendOutcome::Sent => {
            alert.status = if alert.late {
                AlertStatus::LateSent
            } else {
                AlertStatus::Sent
            };
            alert.sent_at = Some(now);
            alert.next_try_at = None;
            alert.last_error = None;
        }
        SendOutcome::Retryable(error) => {
            alert.attempts += 1;
            alert.last_error = Some(error);
            if waited(alert.attempts) > RETRY_FOR {
                alert.status = AlertStatus::Failed;
                alert.next_try_at = None;
            } else {
                alert.next_try_at = Some(now + backoff(alert.attempts));
            }
        }
        SendOutcome::Permanent(error) => {
            alert.attempts += 1;
            alert.last_error = Some(error);
            alert.status = AlertStatus::Failed;
            alert.next_try_at = None;
        }
    }
}

/// Rolls finished occurrences: yearly entries move to the next one with
/// fresh alerts, one-time entries move to Done.
pub fn roll_finished(
    store: &Store,
    settings: &Settings,
    now: DateTime<Utc>,
    effective: impl Fn(&Entry) -> StoreResult<Effective>,
) -> StoreResult<()> {
    for mut entry in store.entries(EntryState::Active)? {
        if occurrence_end(&entry.target(), settings.home_zone) > now {
            continue;
        }
        let eff = effective(&entry)?;
        if eff.repeats_yearly {
            advance_occurrence(&mut entry, settings, now);
        } else {
            entry.state = EntryState::Done;
        }
        entry.updated_at = now;
        store.save_entry(&entry)?;
        sync_alerts(store, &entry, &eff, settings, now)?;
    }
    Ok(())
}

/// When the tick next has work: an alert or retry due, an occurrence
/// ending, or trash to purge.
pub fn next_wake(store: &Store, settings: &Settings) -> StoreResult<Option<DateTime<Utc>>> {
    let ends = store
        .entries(EntryState::Active)?
        .iter()
        .map(|e| occurrence_end(&e.target(), settings.home_zone))
        .min();
    let purge = store.oldest_trashed_at()?.map(|t| t + TRASH_KEEP);
    Ok([store.next_alert_due()?, ends, purge]
        .into_iter()
        .flatten()
        .min())
}
