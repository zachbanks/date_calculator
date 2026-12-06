//! The countdown data model: entries, alerts, templates and settings.

use chrono::{DateTime, NaiveDateTime, NaiveTime, Utc};
use chrono_tz::Tz;
use datekit_core::alert::AlertOffset;
use datekit_core::date_expr::{ParseContext, ParsedExpr};
use datekit_core::repeat::Repeat;
use serde::Serialize;
use std::fmt;
use std::str::FromStr;

/// A notification channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    /// Home Assistant mobile-app push.
    Ha,
    Pushover,
}

impl Channel {
    pub const ALL: [Channel; 2] = [Channel::Ha, Channel::Pushover];

    pub fn as_str(self) -> &'static str {
        match self {
            Channel::Ha => "ha",
            Channel::Pushover => "pushover",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Channel::Ha => "Home Assistant",
            Channel::Pushover => "Pushover",
        }
    }
}

impl FromStr for Channel {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_lowercase().as_str() {
            "ha" | "homeassistant" | "home-assistant" => Ok(Channel::Ha),
            "pushover" => Ok(Channel::Pushover),
            other => Err(format!("unknown channel \"{other}\" (use ha or pushover)")),
        }
    }
}

/// Parses `"ha,pushover"`. Empty text is an empty set (no alerts sent).
pub fn parse_channels(s: &str) -> Result<Vec<Channel>, String> {
    let mut channels = s
        .split(',')
        .filter(|c| !c.trim().is_empty())
        .map(str::parse)
        .collect::<Result<Vec<Channel>, _>>()?;
    channels.sort();
    channels.dedup();
    Ok(channels)
}

pub fn format_channels(channels: &[Channel]) -> String {
    channels
        .iter()
        .map(|c| c.as_str())
        .collect::<Vec<_>>()
        .join(",")
}

/// Pushover priority for an entry's alerts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Priority {
    /// Every alert at normal priority.
    #[default]
    Normal,
    /// The day-of alert (offset 0) at high priority, the rest normal.
    HighDayOf,
    /// Every alert at high priority.
    High,
}

impl Priority {
    pub fn as_str(self) -> &'static str {
        match self {
            Priority::Normal => "normal",
            Priority::HighDayOf => "high-day-of",
            Priority::High => "high",
        }
    }

    /// Whether an alert at `offset` goes out at high priority.
    pub fn is_high_for(self, offset: AlertOffset) -> bool {
        match self {
            Priority::Normal => false,
            Priority::HighDayOf => offset.is_zero(),
            Priority::High => true,
        }
    }
}

impl FromStr for Priority {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_lowercase().as_str() {
            "normal" => Ok(Priority::Normal),
            "high-day-of" => Ok(Priority::HighDayOf),
            "high" => Ok(Priority::High),
            other => Err(format!(
                "unknown priority \"{other}\" (use normal, high-day-of or high)"
            )),
        }
    }
}

/// Where an entry is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EntryState {
    Active,
    /// A one-time entry whose date has passed.
    Done,
    Archived,
    /// Deleted; purged 30 days after `trashed_at`.
    Trashed,
}

impl EntryState {
    pub fn as_str(self) -> &'static str {
        match self {
            EntryState::Active => "active",
            EntryState::Done => "done",
            EntryState::Archived => "archived",
            EntryState::Trashed => "trashed",
        }
    }
}

impl FromStr for EntryState {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "active" => Ok(EntryState::Active),
            "done" => Ok(EntryState::Done),
            "archived" => Ok(EntryState::Archived),
            "trashed" => Ok(EntryState::Trashed),
            other => Err(format!(
                "unknown state \"{other}\" (use active, done, archived or trashed)"
            )),
        }
    }
}

/// What happened to an alert.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AlertStatus {
    /// Waiting for its fire time, or for a retry.
    Pending,
    Sent,
    /// Sent after its fire time (the server was down), tagged "(late)".
    LateSent,
    /// Due more than 24 hours ago when the server saw it. Not sent.
    Missed,
    /// Every retry failed, or the channel refused it.
    Failed,
    /// Already in the past when the alert was scheduled. Not sent.
    Skipped,
}

impl AlertStatus {
    /// For people: "Pending", "Sent Late".
    pub fn label(self) -> &'static str {
        match self {
            AlertStatus::Pending => "Pending",
            AlertStatus::Sent => "Sent",
            AlertStatus::LateSent => "Sent Late",
            AlertStatus::Missed => "Missed",
            AlertStatus::Failed => "Failed",
            AlertStatus::Skipped => "Skipped",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            AlertStatus::Pending => "pending",
            AlertStatus::Sent => "sent",
            AlertStatus::LateSent => "late-sent",
            AlertStatus::Missed => "missed",
            AlertStatus::Failed => "failed",
            AlertStatus::Skipped => "skipped",
        }
    }

    /// Kept through edits: the alert already went out, was missed, or
    /// gave up.
    pub fn is_history(self) -> bool {
        matches!(
            self,
            AlertStatus::Sent | AlertStatus::LateSent | AlertStatus::Missed | AlertStatus::Failed
        )
    }
}

impl FromStr for AlertStatus {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(match s {
            "pending" => AlertStatus::Pending,
            "sent" => AlertStatus::Sent,
            "late-sent" => AlertStatus::LateSent,
            "missed" => AlertStatus::Missed,
            "failed" => AlertStatus::Failed,
            "skipped" => AlertStatus::Skipped,
            other => return Err(format!("unknown alert status \"{other}\"")),
        })
    }
}

/// Server-wide settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub home_zone: Tz,
    /// When date-only alerts fire, in the home zone.
    pub alert_time: NaiveTime,
    pub default_channels: Vec<Channel>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            home_zone: Tz::America__New_York,
            alert_time: NaiveTime::from_hms_opt(9, 0, 0).expect("valid time"),
            default_channels: vec![Channel::Ha],
        }
    }
}

/// A reusable set of alert settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    pub id: i64,
    pub name: String,
    pub offsets: Vec<AlertOffset>,
    /// `None` uses the settings' default channels.
    pub channels: Option<Vec<Channel>>,
    pub color: Option<String>,
    pub priority: Priority,
    /// `None` doesn't repeat.
    pub repeat: Option<Repeat>,
    pub is_default: bool,
}

/// A tracked date.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: i64,
    pub title: String,
    /// The date expression as typed.
    pub date_text: String,
    /// The first occurrence: wall-clock time, in `zone` when set, else
    /// floating (read in the home zone).
    pub target_local: NaiveDateTime,
    /// The current occurrence, the same way. Equal to `target_local`
    /// until a repeat moves it on.
    pub current_local: NaiveDateTime,
    pub has_time: bool,
    /// The zone label as written (`PST`, `America/Los_Angeles`, `UTC-8`).
    pub zone: Option<String>,
    pub note: String,
    pub urls: Vec<String>,
    pub template_id: Option<i64>,
    /// Per-entry overrides; `None` falls back to the template.
    pub color: Option<String>,
    pub offsets: Option<Vec<AlertOffset>>,
    pub channels: Option<Vec<Channel>>,
    pub priority: Option<Priority>,
    /// `None` follows the template; `Some(None)` never repeats.
    pub repeat: Option<Option<Repeat>>,
    /// The group it is shown in on the board; `None` is ungrouped.
    pub group: Option<String>,
    /// How many times the entry has moved to a new occurrence. Alerts
    /// belong to one occurrence.
    pub occurrence: u32,
    pub state: EntryState,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub trashed_at: Option<DateTime<Utc>>,
}

impl Entry {
    /// The current occurrence's target as a parsed value.
    pub fn target(&self) -> ParsedExpr {
        ParsedExpr {
            local: self.current_local,
            has_time: self.has_time,
            zone: self
                .zone
                .as_deref()
                .and_then(|label| ParseContext::default().zones.parse(label)),
        }
    }
}

/// One alert for one entry occurrence on one channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alert {
    pub id: i64,
    pub entry_id: i64,
    pub occurrence: u32,
    pub offset: AlertOffset,
    pub channel: Channel,
    pub fire_at: DateTime<Utc>,
    pub status: AlertStatus,
    pub attempts: u32,
    pub next_try_at: Option<DateTime<Utc>>,
    pub late: bool,
    pub last_error: Option<String>,
    pub sent_at: Option<DateTime<Utc>>,
}

/// An entry's settings after template and default fallbacks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effective {
    pub offsets: Vec<AlertOffset>,
    pub channels: Vec<Channel>,
    pub color: Option<String>,
    pub priority: Priority,
    pub repeat: Option<Repeat>,
    pub template_name: Option<String>,
}

/// The fallback when no template applies.
pub fn builtin_offsets() -> Vec<AlertOffset> {
    datekit_core::alert::parse_offsets("30d,7d,1d,0").expect("valid offsets")
}

impl Effective {
    pub fn resolve(entry: &Entry, template: Option<&Template>, settings: &Settings) -> Effective {
        Effective {
            offsets: entry
                .offsets
                .clone()
                .or_else(|| template.map(|t| t.offsets.clone()))
                .unwrap_or_else(builtin_offsets),
            channels: entry
                .channels
                .clone()
                .or_else(|| template.and_then(|t| t.channels.clone()))
                .unwrap_or_else(|| settings.default_channels.clone()),
            color: entry
                .color
                .clone()
                .or_else(|| template.and_then(|t| t.color.clone())),
            priority: entry
                .priority
                .or(template.map(|t| t.priority))
                .unwrap_or_default(),
            repeat: entry
                .repeat
                .unwrap_or_else(|| template.and_then(|t| t.repeat)),
            template_name: template.map(|t| t.name.clone()),
        }
    }
}

/// Checks a color: `#rgb` or `#rrggbb`.
pub fn validate_color(color: &str) -> Result<String, String> {
    let hex = color.trim().strip_prefix('#').unwrap_or("");
    if matches!(hex.len(), 3 | 6) && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        Ok(format!("#{}", hex.to_lowercase()))
    } else {
        Err(format!(
            "invalid color \"{color}\" (use a hex color like #2563eb)"
        ))
    }
}

/// Checks a template name: letters, digits, `-` and `_`.
pub fn validate_template_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
    {
        Ok(name.to_string())
    } else {
        Err("a template name needs letters, digits, - or _ only".to_string())
    }
}

/// Checks a URL: http or https only, so a link can't run script.
pub fn validate_url(url: &str) -> Result<String, String> {
    let url = url.trim();
    let lower = url.to_lowercase();
    if (lower.starts_with("https://") || lower.starts_with("http://")) && url.len() > 8 {
        Ok(url.to_string())
    } else {
        Err(format!("invalid URL \"{url}\" (use http:// or https://)"))
    }
}

impl fmt::Display for Channel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
