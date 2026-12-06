//! What the user sees for an entry: the countdown, dates in the home
//! zone, alerts. Used by the JSON API.

use crate::model::{Alert, AlertStatus, Channel, Effective, Entry, EntryState, Settings};
use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use chrono_tz::Tz;
use datekit_core::calc::ClockStyle;
use datekit_core::date_expr::ParsedExpr;
use datekit_core::duration::diff;
use datekit_core::zone::local_to_utc_lenient;
use serde::Serialize;

/// The moment the current occurrence is over: the target instant for a
/// timed entry, the end of the day (home zone) for a date-only one.
pub fn occurrence_end(target: &ParsedExpr, home: Tz) -> DateTime<Utc> {
    if target.has_time {
        target_instant(target, home)
    } else {
        let next_day = target.local.date() + Duration::days(1);
        local_to_utc_lenient(home, next_day.and_hms_opt(0, 0, 0).expect("midnight"))
    }
}

/// The instant a target names. A zoned time skipped by daylight saving
/// (rejected at input) falls back to the lenient reading.
pub fn target_instant(target: &ParsedExpr, home: Tz) -> DateTime<Utc> {
    target
        .instant(home)
        .unwrap_or_else(|_| local_to_utc_lenient(home, target.local))
}

/// The target as wall-clock time in the home zone. Date-only values
/// never shift.
pub fn target_in_home(target: &ParsedExpr, home: Tz) -> NaiveDateTime {
    if target.zone.is_some() {
        target_instant(target, home)
            .with_timezone(&home)
            .naive_local()
    } else {
        target.local
    }
}

/// The date in home-zone form, e.g. "Tuesday, November 24, 2026" or
/// "Monday, July 20, 2026 9:00 PM EDT".
pub fn when_home(target: &ParsedExpr, home: Tz) -> String {
    let local = target_in_home(target, home);
    if target.has_time {
        let abbr = target_instant(target, home)
            .with_timezone(&home)
            .format("%Z");
        format!("{} {abbr}", ClockStyle::Hour12.format(local))
    } else {
        ClockStyle::Hour12.format_date_only(local)
    }
}

/// The time as written, for zoned targets: "6:00 PM PDT".
pub fn when_original(target: &ParsedExpr, home: Tz) -> Option<String> {
    let zone = target.zone.as_ref()?;
    let instant = target_instant(target, home);
    Some(format!(
        "{} {}",
        ClockStyle::Hour12.format_time(zone.from_utc(instant)),
        zone.abbreviation_at(instant)
    ))
}

/// The big number on a card and the line under it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Countdown {
    /// "42", "Today", "5h 12m".
    pub value: String,
    /// "days", "day", "left", "days ago", or "" for Today.
    pub unit: String,
    /// "1 month, 11 days", or the exact time when under two days.
    pub breakdown: String,
    /// Signed whole days from today to the target date (home zone).
    pub days: i64,
    pub past: bool,
}

impl Countdown {
    /// One line: "42 days", "Today", "5h 12m left", "3 days ago".
    pub fn text(&self) -> String {
        if self.unit.is_empty() {
            self.value.clone()
        } else {
            format!("{} {}", self.value, self.unit)
        }
    }
}

pub fn countdown(target: &ParsedExpr, home: Tz, now: DateTime<Utc>) -> Countdown {
    let today = now.with_timezone(&home).date_naive();
    let local = target_in_home(target, home);
    let days = (local.date() - today).num_days();
    let remaining = target_instant(target, home) - now;

    if target.has_time && remaining > Duration::zero() && remaining < Duration::hours(48) {
        let minutes = (remaining.num_seconds() + 59) / 60;
        return Countdown {
            value: format!("{}h {}m", minutes / 60, minutes % 60),
            unit: "left".into(),
            breakdown: ClockStyle::Hour12.format(local),
            days,
            past: false,
        };
    }

    let breakdown = calendar_breakdown(today.and_hms_opt(0, 0, 0).expect("midnight"), local);
    let (value, unit, past) = match days {
        0 => ("Today".to_string(), String::new(), false),
        d if d > 0 => (d.to_string(), plural(d, "day", "days"), false),
        d => (
            (-d).to_string(),
            format!("{} ago", plural(-d, "day", "days")),
            true,
        ),
    };
    Countdown {
        value,
        unit,
        breakdown,
        days,
        past,
    }
}

fn plural(n: i64, one: &str, many: &str) -> String {
    if n == 1 { one.into() } else { many.into() }
}

/// "2 months, 17 days" between two dates; empty within a day.
fn calendar_breakdown(from: NaiveDateTime, to: NaiveDateTime) -> String {
    let d = diff(from, to.date().and_hms_opt(0, 0, 0).expect("midnight"));
    let mut parts = Vec::new();
    for (n, one, many) in [
        (d.years, "year", "years"),
        (d.months, "month", "months"),
        (d.days, "day", "days"),
    ] {
        if n > 0 {
            parts.push(format!("{n} {}", plural(n, one, many)));
        }
    }
    parts.join(", ")
}

/// An alert as shown on a card and in the API.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AlertView {
    pub offset: String,
    /// "7 days before", "At the time", "On the day".
    pub label: String,
    pub channel: Channel,
    pub fire_at: DateTime<Utc>,
    /// The fire time in home-zone form.
    pub fire_at_home: String,
    pub status: AlertStatus,
    pub attempts: u32,
    pub last_error: Option<String>,
    pub sent_at: Option<DateTime<Utc>>,
}

impl AlertView {
    pub fn new(alert: &Alert, has_time: bool, home: Tz) -> AlertView {
        let label = if alert.offset.is_zero() {
            if has_time {
                "At the time"
            } else {
                "On the day"
            }
            .to_string()
        } else {
            format!("{} before", alert.offset.describe())
        };
        AlertView {
            offset: alert.offset.to_string(),
            label,
            channel: alert.channel,
            fire_at: alert.fire_at,
            fire_at_home: ClockStyle::Hour12
                .format(alert.fire_at.with_timezone(&home).naive_local()),
            status: alert.status,
            attempts: alert.attempts,
            last_error: alert.last_error.clone(),
            sent_at: alert.sent_at,
        }
    }
}

/// The parsed target in the API.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TargetView {
    /// Wall-clock time as written (in `zone` when set).
    pub local: NaiveDateTime,
    pub has_time: bool,
    pub zone: Option<String>,
    /// The instant it names.
    pub instant: DateTime<Utc>,
    /// Home-zone form.
    pub when: String,
    /// The time as written, for zoned targets.
    pub when_original: Option<String>,
}

impl TargetView {
    pub fn new(target: &ParsedExpr, home: Tz) -> TargetView {
        TargetView {
            local: target.local,
            has_time: target.has_time,
            zone: target.zone.as_ref().map(|z| z.label().to_string()),
            instant: target_instant(target, home),
            when: when_home(target, home),
            when_original: when_original(target, home),
        }
    }
}

/// An entry with everything a client shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct EntryView {
    pub id: i64,
    pub title: String,
    pub date_text: String,
    pub state: EntryState,
    /// The web page for this entry.
    pub web_url: String,
    pub target: TargetView,
    pub countdown: Countdown,
    pub note: String,
    pub urls: Vec<String>,
    pub template: Option<String>,
    pub color: Option<String>,
    pub offsets: Vec<String>,
    pub channels: Vec<Channel>,
    pub priority: &'static str,
    /// Short form ("2w"); `None` doesn't repeat.
    pub repeat: Option<String>,
    /// Plain words, e.g. "Every 2 Weeks".
    pub repeat_text: Option<String>,
    /// The board group; `None` is ungrouped.
    pub group: Option<String>,
    /// Which values are set on the entry itself (not from its template).
    pub overrides: Overrides,
    pub occurrence: u32,
    /// Alerts of the current occurrence, by fire time.
    pub alerts: Vec<AlertView>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub trashed_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Overrides {
    /// The template is chosen, not following the default.
    pub template: bool,
    pub offsets: bool,
    pub channels: bool,
    pub color: bool,
    pub priority: bool,
    pub repeat: bool,
}

impl EntryView {
    pub fn new(
        entry: &Entry,
        effective: &Effective,
        alerts: &[Alert],
        settings: &Settings,
        public_url: &str,
        now: DateTime<Utc>,
    ) -> EntryView {
        let home = settings.home_zone;
        let target = entry.target();
        EntryView {
            id: entry.id,
            title: entry.title.clone(),
            date_text: entry.date_text.clone(),
            state: entry.state,
            web_url: format!("{public_url}/entries/{}", entry.id),
            target: TargetView::new(&target, home),
            countdown: countdown(&target, home, now),
            note: entry.note.clone(),
            urls: entry.urls.clone(),
            template: effective.template_name.clone(),
            color: effective.color.clone(),
            offsets: effective.offsets.iter().map(ToString::to_string).collect(),
            channels: effective.channels.clone(),
            priority: effective.priority.as_str(),
            repeat: effective.repeat.map(|r| r.to_string()),
            repeat_text: effective.repeat.map(|r| r.describe()),
            group: entry.group.clone(),
            overrides: Overrides {
                template: entry.template_id.is_some(),
                offsets: entry.offsets.is_some(),
                channels: entry.channels.is_some(),
                color: entry.color.is_some(),
                priority: entry.priority.is_some(),
                repeat: entry.repeat.is_some(),
            },
            occurrence: entry.occurrence,
            alerts: alerts
                .iter()
                .filter(|a| a.occurrence == entry.occurrence)
                .map(|a| AlertView::new(a, entry.has_time, home))
                .collect(),
            created_at: entry.created_at,
            updated_at: entry.updated_at,
            trashed_at: entry.trashed_at,
        }
    }
}
