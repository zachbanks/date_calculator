//! Repeat schedules: "every N days, weeks, months or years". Written
//! `<number><unit>` with units `d`, `w`, `mo` and `y` (`2w`, `3mo`), or
//! a word: `daily`, `weekly`, `monthly`, `yearly`.
//!
//! Occurrences count from the first date, so a monthly repeat from
//! January 31 lands on February 28 and then March 31; it never drifts.

use chrono::{Days, Months, NaiveDateTime};
use std::fmt;
use std::str::FromStr;

/// The unit of a [`Repeat`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RepeatUnit {
    Days,
    Weeks,
    Months,
    Years,
}

impl RepeatUnit {
    fn suffix(self) -> &'static str {
        match self {
            RepeatUnit::Days => "d",
            RepeatUnit::Weeks => "w",
            RepeatUnit::Months => "mo",
            RepeatUnit::Years => "y",
        }
    }

    fn name(self) -> &'static str {
        match self {
            RepeatUnit::Days => "Day",
            RepeatUnit::Weeks => "Week",
            RepeatUnit::Months => "Month",
            RepeatUnit::Years => "Year",
        }
    }

    /// The iCalendar FREQ value, e.g. "WEEKLY".
    pub fn freq(self) -> &'static str {
        match self {
            RepeatUnit::Days => "DAILY",
            RepeatUnit::Weeks => "WEEKLY",
            RepeatUnit::Months => "MONTHLY",
            RepeatUnit::Years => "YEARLY",
        }
    }
}

/// Every `every` `unit`s. `every` is at least 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Repeat {
    pub every: u32,
    pub unit: RepeatUnit,
}

impl Repeat {
    /// Every year.
    pub const YEARLY: Repeat = Repeat {
        every: 1,
        unit: RepeatUnit::Years,
    };

    /// The `n`th occurrence after `first` (0 is `first`), or `None` past
    /// the end of the calendar. Month and year steps clamp to the end of
    /// a short month.
    pub fn nth(&self, first: NaiveDateTime, n: u32) -> Option<NaiveDateTime> {
        let steps = self.every.checked_mul(n)?;
        match self.unit {
            RepeatUnit::Days => first.checked_add_days(Days::new(steps.into())),
            RepeatUnit::Weeks => first.checked_add_days(Days::new(u64::from(steps) * 7)),
            RepeatUnit::Months => first.checked_add_months(Months::new(steps)),
            RepeatUnit::Years => first.checked_add_months(Months::new(steps.checked_mul(12)?)),
        }
    }

    /// For people: "Every Year", "Every 2 Weeks".
    pub fn describe(&self) -> String {
        match self.every {
            1 => format!("Every {}", self.unit.name()),
            n => format!("Every {n} {}s", self.unit.name()),
        }
    }

    /// The iCalendar RRULE value: `FREQ=WEEKLY;INTERVAL=2`.
    pub fn rrule(&self) -> String {
        match self.every {
            1 => format!("FREQ={}", self.unit.freq()),
            n => format!("FREQ={};INTERVAL={n}", self.unit.freq()),
        }
    }
}

impl fmt::Display for Repeat {
    /// The short form, which parses back: `2w`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.every, self.unit.suffix())
    }
}

/// Why a repeat couldn't be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepeatError(pub String);

impl fmt::Display for RepeatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid repeat \"{}\": use a number and d, w, mo or y (2w, 3mo, 1y)",
            self.0
        )
    }
}

impl std::error::Error for RepeatError {}

impl FromStr for Repeat {
    type Err = RepeatError;

    fn from_str(text: &str) -> Result<Repeat, RepeatError> {
        let s = text.trim().to_ascii_lowercase();
        let err = || RepeatError(text.trim().to_string());
        let unit_of = |word: &str| match word {
            "daily" => Some(RepeatUnit::Days),
            "weekly" => Some(RepeatUnit::Weeks),
            "monthly" => Some(RepeatUnit::Months),
            "yearly" => Some(RepeatUnit::Years),
            _ => None,
        };
        if let Some(unit) = unit_of(&s) {
            return Ok(Repeat { every: 1, unit });
        }
        let split = s.find(|c: char| !c.is_ascii_digit()).ok_or_else(err)?;
        let (number, suffix) = s.split_at(split);
        let unit = match suffix {
            "d" => RepeatUnit::Days,
            "w" => RepeatUnit::Weeks,
            "mo" => RepeatUnit::Months,
            "y" => RepeatUnit::Years,
            _ => return Err(err()),
        };
        let every: u32 = number.parse().map_err(|_| err())?;
        if every == 0 {
            return Err(err());
        }
        Ok(Repeat { every, unit })
    }
}
