//! Alert scheduling: which alerts an entry should have, keeping them in
//! step with edits, rolling yearly entries forward, and the tick that
//! sends what is due.

use crate::model::{Alert, AlertStatus, Channel, Effective, Entry, EntryState, Settings};
use crate::sender::{Message, SendOutcome};
use crate::store::{Store, StoreResult};
use crate::view::{occurrence_end, when_home, when_original};
use chrono::{DateTime, Duration, Utc};
use datekit_core::alert::{AlertOffset, fire_time};
use datekit_core::repeat::Repeat;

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

impl Planned {
    /// A new, unsaved alert for `entry`'s current occurrence.
    pub fn to_alert(&self, entry: &Entry, now: DateTime<Utc>) -> Alert {
        Alert {
            id: 0,
            entry_id: entry.id,
            occurrence: entry.occurrence,
            offset: self.offset,
            channel: self.channel,
            fire_at: self.fire_at,
            status: initial_status(self.fire_at, now),
            attempts: 0,
            next_try_at: None,
            late: false,
            last_error: None,
            sent_at: None,
        }
    }

    fn matches(&self, a: &Alert) -> bool {
        a.offset == self.offset && a.channel == self.channel && a.fire_at == self.fire_at
    }
}

/// Whether `sync_alerts` keeps an existing alert whatever the plan says:
/// history, and a retry still in flight when its entry finished.
fn keep_always(alert: &Alert, entry: &Entry) -> bool {
    alert.status.is_history()
        || (entry.state == EntryState::Done
            && alert.status == AlertStatus::Pending
            && alert.attempts > 0)
}

/// Brings an entry's stored alerts in line with its plan.
///
/// - History (sent, missed, failed) is always kept, and so is a retry in
///   flight when the entry moved to Done.
/// - Alerts that still match the plan exactly are kept as they are, so a
///   retrying alert isn't reset by an unrelated edit.
/// - Everything else for the current occurrence is replaced. A new alert
///   whose fire time has passed is skipped, never fired, and isn't added
///   at all when the same offset and channel is already history.
pub fn sync_alerts(
    store: &Store,
    entry: &Entry,
    effective: &Effective,
    settings: &Settings,
    now: DateTime<Utc>,
) -> StoreResult<()> {
    let planned = if entry.state == EntryState::Active {
        plan(entry, effective, settings)
    } else {
        Vec::new()
    };
    let mut kept = Vec::new();
    for alert in store.alerts_for(entry.id)? {
        if alert.occurrence != entry.occurrence {
            continue;
        }
        if keep_always(&alert, entry) || planned.iter().any(|p| p.matches(&alert)) {
            kept.push(alert);
        } else {
            store.delete_alert(alert.id)?;
        }
    }
    for p in planned {
        let alert = p.to_alert(entry, now);
        let duplicate = kept.iter().any(|a| {
            p.matches(a)
                || (alert.status == AlertStatus::Skipped
                    && a.status.is_history()
                    && a.offset == p.offset
                    && a.channel == p.channel)
        });
        if !duplicate {
            store.insert_alert(&alert)?;
        }
    }
    Ok(())
}

/// Moves a repeating entry to its first occurrence that isn't over yet.
/// Occurrences count from the first date, so they never drift. Returns
/// whether the occurrence changed.
pub fn advance_occurrence(
    entry: &mut Entry,
    repeat: Repeat,
    settings: &Settings,
    now: DateTime<Utc>,
) -> bool {
    let start = entry.current_local;
    // Bounded so a far-past daily repeat can't loop forever.
    for n in 1..=100_000 {
        if occurrence_end(&entry.target(), settings.home_zone) > now {
            break;
        }
        match repeat.nth(entry.target_local, n) {
            Some(next) if next > entry.current_local => entry.current_local = next,
            Some(_) => {}
            None => break,
        }
    }
    let moved = entry.current_local != start;
    if moved {
        entry.occurrence += 1;
    }
    moved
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

/// An entry's effective settings: its own overrides, then its template,
/// or the current default template when it has none.
pub fn effective(store: &Store, entry: &Entry, settings: &Settings) -> StoreResult<Effective> {
    let template = match entry.template_id {
        Some(id) => store.template(id)?,
        None => store.default_template()?,
    };
    Ok(Effective::resolve(entry, template.as_ref(), settings))
}

/// Saves `entry` after a change and brings its alerts in line. An
/// active entry whose occurrence is over moves to its next year when it
/// repeats, or to Done when it doesn't. Sets `entry.id` on insert.
pub fn refresh(
    store: &Store,
    entry: &mut Entry,
    settings: &Settings,
    now: DateTime<Utc>,
) -> StoreResult<()> {
    let eff = effective(store, entry, settings)?;
    if entry.state == EntryState::Active {
        if let Some(repeat) = eff.repeat {
            advance_occurrence(entry, repeat, settings, now);
        } else if occurrence_end(&entry.target(), settings.home_zone) <= now {
            entry.state = EntryState::Done;
        }
    }
    entry.id = store.save_entry(entry)?;
    sync_alerts(store, entry, &eff, settings, now)
}

/// Refreshes every active entry, after a change that can affect any of
/// them (settings, or a template that may be the default).
pub fn refresh_all(store: &Store, now: DateTime<Utc>) -> StoreResult<()> {
    let settings = store.settings()?;
    for mut entry in store.entries(EntryState::Active)? {
        refresh(store, &mut entry, &settings, now)?;
    }
    Ok(())
}

/// Rolls finished occurrences: yearly entries move to the next one with
/// fresh alerts, one-time entries move to Done.
pub fn roll_finished(store: &Store, settings: &Settings, now: DateTime<Utc>) -> StoreResult<()> {
    for mut entry in store.entries(EntryState::Active)? {
        if occurrence_end(&entry.target(), settings.home_zone) <= now {
            entry.updated_at = now;
            refresh(store, &mut entry, settings, now)?;
        }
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
