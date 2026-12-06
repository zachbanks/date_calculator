//! Alert offsets ("how long before the date") and the math that turns a
//! target and an offset into the UTC instant the alert fires.
//!
//! Offset grammar: comma-separated `<number><unit>`, units `m` (minutes),
//! `h`, `d`, `w`, `mo` (months) and `y`, plus `0` for "at the date". Note
//! that `m` means minutes here, the opposite of dcalc's `1m` = one month
//! shorthand; months are always `mo`.

use crate::date_expr::ParsedExpr;
use crate::zone::{Zone, local_to_utc_lenient};
use chrono::{DateTime, Days, Duration, Months, NaiveDateTime, NaiveTime, Utc};
use chrono_tz::Tz;
use std::fmt;
use std::str::FromStr;

/// The unit of an [`AlertOffset`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OffsetUnit {
    Minutes,
    Hours,
    Days,
    Weeks,
    Months,
    Years,
}

impl OffsetUnit {
    fn suffix(self) -> &'static str {
        match self {
            OffsetUnit::Minutes => "m",
            OffsetUnit::Hours => "h",
            OffsetUnit::Days => "d",
            OffsetUnit::Weeks => "w",
            OffsetUnit::Months => "mo",
            OffsetUnit::Years => "y",
        }
    }

    fn from_suffix(s: &str) -> Option<OffsetUnit> {
        Some(match s {
            "m" => OffsetUnit::Minutes,
            "h" => OffsetUnit::Hours,
            "d" => OffsetUnit::Days,
            "w" => OffsetUnit::Weeks,
            "mo" => OffsetUnit::Months,
            "y" => OffsetUnit::Years,
            _ => return None,
        })
    }

    /// Rough length in minutes, only for ordering offsets by lead time.
    fn approx_minutes(self) -> u64 {
        match self {
            OffsetUnit::Minutes => 1,
            OffsetUnit::Hours => 60,
            OffsetUnit::Days => 1_440,
            OffsetUnit::Weeks => 10_080,
            OffsetUnit::Months => 43_830,
            OffsetUnit::Years => 525_960,
        }
    }
}

/// How long before the target an alert fires, e.g. `30d` or `2h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AlertOffset {
    pub amount: u32,
    pub unit: OffsetUnit,
}

impl AlertOffset {
    /// "At the date / at the time".
    pub const ZERO: AlertOffset = AlertOffset {
        amount: 0,
        unit: OffsetUnit::Minutes,
    };

    pub fn new(amount: u32, unit: OffsetUnit) -> AlertOffset {
        if amount == 0 {
            AlertOffset::ZERO
        } else {
            AlertOffset { amount, unit }
        }
    }

    pub fn is_zero(self) -> bool {
        self.amount == 0
    }

    /// Approximate lead time, for sorting longest-first.
    pub fn approx_minutes(self) -> u64 {
        u64::from(self.amount) * self.unit.approx_minutes()
    }

    /// Human form for messages: "30 days", "2 hours", "1 month".
    pub fn describe(self) -> String {
        let name = match self.unit {
            OffsetUnit::Minutes => "minute",
            OffsetUnit::Hours => "hour",
            OffsetUnit::Days => "day",
            OffsetUnit::Weeks => "week",
            OffsetUnit::Months => "month",
            OffsetUnit::Years => "year",
        };
        let plural = if self.amount == 1 { "" } else { "s" };
        format!("{} {name}{plural}", self.amount)
    }
}

impl fmt::Display for AlertOffset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_zero() {
            write!(f, "0")
        } else {
            write!(f, "{}{}", self.amount, self.unit.suffix())
        }
    }
}

/// An alert offset that couldn't be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlertOffsetError(pub String);

impl fmt::Display for AlertOffsetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "could not read alert offset \"{}\" (use a number and m, h, d, w, mo or y, e.g. 30d, or 0)",
            self.0
        )
    }
}

impl std::error::Error for AlertOffsetError {}

impl FromStr for AlertOffset {
    type Err = AlertOffsetError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let text = s.trim().to_lowercase();
        let err = || AlertOffsetError(s.trim().to_string());
        if text == "0" {
            return Ok(AlertOffset::ZERO);
        }
        let split = text
            .find(|c: char| !c.is_ascii_digit())
            .filter(|&i| i > 0)
            .ok_or_else(err)?;
        let (digits, suffix) = text.split_at(split);
        let amount: u32 = digits.parse().map_err(|_| err())?;
        let unit = OffsetUnit::from_suffix(suffix).ok_or_else(err)?;
        Ok(AlertOffset::new(amount, unit))
    }
}

/// Parses a comma-separated offset list like `"30d,7d,1d,0"`. Duplicates
/// are dropped and the result is ordered longest lead time first.
pub fn parse_offsets(s: &str) -> Result<Vec<AlertOffset>, AlertOffsetError> {
    if s.trim().is_empty() {
        return Err(AlertOffsetError(String::new()));
    }
    let mut offsets = s
        .split(',')
        .map(str::parse)
        .collect::<Result<Vec<AlertOffset>, _>>()?;
    normalize_offsets(&mut offsets);
    Ok(offsets)
}

/// Parses an alert list as people type it: offsets like `"30d,7d"`,
/// where the day-of alert (`0`) is implied. A `!0` item skips it. An
/// empty list is just the day-of alert.
pub fn parse_alert_list(s: &str) -> Result<Vec<AlertOffset>, AlertOffsetError> {
    let mut day_of = true;
    let mut offsets = Vec::new();
    for item in s.split(',').map(str::trim).filter(|i| !i.is_empty()) {
        if item == "!0" {
            day_of = false;
        } else {
            offsets.push(item.parse()?);
        }
    }
    offsets.retain(|o: &AlertOffset| !o.is_zero());
    if day_of {
        offsets.push(AlertOffset::ZERO);
    }
    normalize_offsets(&mut offsets);
    Ok(offsets)
}

/// The inverse of [`parse_alert_list`]: the lead offsets, plus `!0`
/// when there is no day-of alert.
pub fn format_alert_list(offsets: &[AlertOffset]) -> String {
    let mut items: Vec<String> = offsets
        .iter()
        .filter(|o| !o.is_zero())
        .map(ToString::to_string)
        .collect();
    if !offsets.iter().any(|o| o.is_zero()) {
        items.push("!0".into());
    }
    items.join(",")
}

/// Drops duplicates and orders longest lead time first.
pub fn normalize_offsets(offsets: &mut Vec<AlertOffset>) {
    offsets.sort_by_key(|o| (std::cmp::Reverse(o.approx_minutes()), o.unit));
    offsets.dedup();
}

/// Formats offsets back to the comma-separated list form.
pub fn format_offsets(offsets: &[AlertOffset]) -> String {
    offsets
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// The UTC instant an alert at `offset` before `target` fires.
///
/// - Date-only targets fire at `alert_time` (home zone) on the offset
///   day. Minute and hour offsets count back from that time.
/// - Targets with a time fire exactly `offset` before it. Minute and hour
///   offsets are elapsed time; day, week, month and year offsets keep the
///   wall-clock time in the target's zone (its written zone, else home),
///   so a 9:00 AM target alerts at 9:00 AM across a daylight saving
///   change.
/// - Month and year offsets follow the calendar: one month before Mar 31
///   is Feb 28.
pub fn fire_time(
    target: &ParsedExpr,
    offset: AlertOffset,
    home: Tz,
    alert_time: NaiveTime,
) -> DateTime<Utc> {
    let zone = target.zone.clone().unwrap_or_else(|| Zone::region(home));
    let local = if target.has_time {
        target.local
    } else {
        target.local.date().and_time(alert_time)
    };

    match offset.unit {
        OffsetUnit::Minutes | OffsetUnit::Hours => {
            let minutes = i64::from(offset.amount)
                * if offset.unit == OffsetUnit::Hours {
                    60
                } else {
                    1
                };
            to_utc(&zone, local) - Duration::minutes(minutes)
        }
        _ => to_utc(&zone, calendar_back(local, offset)),
    }
}

fn to_utc(zone: &Zone, local: NaiveDateTime) -> DateTime<Utc> {
    match zone {
        Zone::Region { tz, .. } => local_to_utc_lenient(*tz, local),
        Zone::Fixed { .. } => zone.to_utc(local).expect("fixed offsets have no gaps"),
    }
}

/// `local` moved back by a day/week/month/year offset on the calendar.
/// Out-of-range results clamp to the earliest representable date.
fn calendar_back(local: NaiveDateTime, offset: AlertOffset) -> NaiveDateTime {
    let n = offset.amount;
    let moved = match offset.unit {
        OffsetUnit::Days => local.checked_sub_days(Days::new(n.into())),
        OffsetUnit::Weeks => local.checked_sub_days(Days::new(u64::from(n) * 7)),
        OffsetUnit::Months => local.checked_sub_months(Months::new(n)),
        OffsetUnit::Years => n
            .checked_mul(12)
            .and_then(|m| local.checked_sub_months(Months::new(m))),
        OffsetUnit::Minutes | OffsetUnit::Hours => Some(local),
    };
    moved.unwrap_or(NaiveDateTime::MIN)
}
