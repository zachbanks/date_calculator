//! Calendar-aware difference between two dates, plus human-readable
//! formatting of that difference.

use chrono::{Months, NaiveDate};

/// The breakdown of the time span between two dates.
///
/// The years/months/days fields are a *calendar* breakdown (like you'd
/// count on a wall calendar), not a division of `total_days`. For
/// example, Jan 1 to Mar 1 is "2 months, 0 days" even though February has
/// 28 or 29 days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateDiff {
    pub years: i64,
    pub months: i64,
    pub days: i64,
    /// Total whole days between the two dates, regardless of calendar
    /// boundaries. Always non-negative.
    pub total_days: i64,
    /// `true` if the first date passed to [`diff`] is on or before the
    /// second. `false` means the two arguments were in reverse
    /// chronological order.
    pub in_order: bool,
}

/// Computes the calendar-aware difference between `start` and `end`.
///
/// Works regardless of which date is earlier; check [`DateDiff::in_order`]
/// to see whether `start` was in fact the earlier of the two.
///
/// # Examples
///
/// ```
/// use chrono::NaiveDate;
/// use date_calculator::duration::diff;
///
/// let start = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
/// let end = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap();
/// let d = diff(start, end);
/// assert_eq!((d.years, d.months, d.days), (0, 2, 0));
/// ```
pub fn diff(start: NaiveDate, end: NaiveDate) -> DateDiff {
    let in_order = start <= end;
    let (from, to) = if in_order { (start, end) } else { (end, start) };

    let total_days = (to - from).num_days();

    // Greedily add as many whole years, then whole months, as possible
    // without overshooting `to`; whatever's left is the day remainder.
    // This mirrors the intuitive "add months, then count leftover days"
    // mental model and, unlike a plain Y/M/D subtraction, never needs a
    // multi-level borrow (e.g. Jan 31 -> Mar 1 is unambiguously "1 month,
    // 1 day": Jan 31 + 1 month clamps to Feb 28, then 1 day to Mar 1).
    let mut years = 0i64;
    let mut candidate = from;
    while let Some(next) = candidate.checked_add_months(Months::new(12)) {
        if next > to {
            break;
        }
        candidate = next;
        years += 1;
    }

    let mut months = 0i64;
    while let Some(next) = candidate.checked_add_months(Months::new(1)) {
        if next > to {
            break;
        }
        candidate = next;
        months += 1;
    }

    let days = (to - candidate).num_days();

    DateDiff {
        years,
        months,
        days,
        total_days,
        in_order,
    }
}

/// How a [`DateDiff`] should be rendered as text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutputFormat {
    /// e.g. "2 months, 0 days (59 total days)"
    #[default]
    Long,
    /// e.g. "59 days"
    Short,
}

/// Renders a [`DateDiff`] as a human-readable string in the given style.
///
/// # Examples
///
/// ```
/// use chrono::NaiveDate;
/// use date_calculator::duration::{diff, format_human, OutputFormat};
///
/// let start = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
/// let end = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
/// assert_eq!(format_human(&diff(start, end), OutputFormat::Long), "same day (0 total days)");
/// ```
pub fn format_human(d: &DateDiff, format: OutputFormat) -> String {
    match format {
        OutputFormat::Short => {
            format!(
                "{} {}",
                format_with_commas(d.total_days),
                pluralize(d.total_days, "day")
            )
        }
        OutputFormat::Long => {
            let breakdown = if d.years == 0 && d.months == 0 && d.days == 0 {
                "same day".to_string()
            } else {
                let mut parts = Vec::new();
                if d.years > 0 {
                    parts.push(format!(
                        "{} {}",
                        format_with_commas(d.years),
                        pluralize(d.years, "year")
                    ));
                }
                if d.months > 0 {
                    parts.push(format!(
                        "{} {}",
                        format_with_commas(d.months),
                        pluralize(d.months, "month")
                    ));
                }
                if d.days > 0 || parts.is_empty() {
                    parts.push(format!(
                        "{} {}",
                        format_with_commas(d.days),
                        pluralize(d.days, "day")
                    ));
                }
                parts.join(", ")
            };
            format!(
                "{breakdown} ({} total {})",
                format_with_commas(d.total_days),
                pluralize(d.total_days, "day")
            )
        }
    }
}

/// Returns `singular` or `singular` + "s" depending on `n`.
fn pluralize(n: i64, singular: &str) -> String {
    if n == 1 {
        singular.to_string()
    } else {
        format!("{singular}s")
    }
}

/// Formats `n` with a comma every 3 digits (e.g. `7670` -> `"7,670"`).
/// `years`/`months`/`days` rarely need it, but `total_days` regularly
/// does for multi-decade spans.
fn format_with_commas(n: i64) -> String {
    let sign = if n < 0 { "-" } else { "" };
    let digits = n.unsigned_abs().to_string();

    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(ch);
    }

    format!("{sign}{grouped}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn same_date_is_zero() {
        let diff = diff(d(2026, 7, 8), d(2026, 7, 8));
        assert_eq!((diff.years, diff.months, diff.days, diff.total_days), (0, 0, 0, 0));
        assert!(diff.in_order);
    }

    #[test]
    fn simple_day_difference() {
        let diff = diff(d(2026, 7, 1), d(2026, 7, 8));
        assert_eq!((diff.years, diff.months, diff.days, diff.total_days), (0, 0, 7, 7));
    }

    #[test]
    fn month_boundary_with_shorter_next_month() {
        // Jan 31 -> Mar 1: exactly 1 month + 1 day on a calendar (Jan 31 -> Feb 28/29
        // is "1 month", then Feb 28/29 -> Mar 1 is "1 day").
        let diff = diff(d(2026, 1, 31), d(2026, 3, 1));
        assert_eq!((diff.years, diff.months, diff.days), (0, 1, 1));
        assert_eq!(diff.total_days, 29);
    }

    #[test]
    fn exact_months_no_day_borrow() {
        let diff = diff(d(2026, 1, 1), d(2026, 3, 1));
        assert_eq!((diff.years, diff.months, diff.days), (0, 2, 0));
    }

    #[test]
    fn year_boundary() {
        let diff = diff(d(2024, 6, 15), d(2026, 7, 8));
        assert_eq!((diff.years, diff.months, diff.days), (2, 0, 23));
    }

    #[test]
    fn reversed_order_is_detected_and_magnitude_matches() {
        let forward = diff(d(2026, 1, 1), d(2026, 7, 8));
        let backward = diff(d(2026, 7, 8), d(2026, 1, 1));
        assert!(forward.in_order);
        assert!(!backward.in_order);
        assert_eq!(forward.total_days, backward.total_days);
        assert_eq!(
            (forward.years, forward.months, forward.days),
            (backward.years, backward.months, backward.days)
        );
    }

    #[test]
    fn leap_year_february() {
        // 2028 is a leap year; Feb 1 -> Mar 1 should be exactly 1 month.
        let diff = diff(d(2028, 2, 1), d(2028, 3, 1));
        assert_eq!((diff.years, diff.months, diff.days), (0, 1, 0));
        assert_eq!(diff.total_days, 29);
    }

    #[test]
    fn format_short() {
        let diff = diff(d(2026, 1, 1), d(2026, 1, 8));
        assert_eq!(format_human(&diff, OutputFormat::Short), "7 days");
    }

    #[test]
    fn format_long_same_day() {
        let diff = diff(d(2026, 1, 1), d(2026, 1, 1));
        assert_eq!(format_human(&diff, OutputFormat::Long), "same day (0 total days)");
    }

    #[test]
    fn format_long_breakdown() {
        let diff = diff(d(2024, 6, 15), d(2026, 7, 8));
        assert_eq!(
            format_human(&diff, OutputFormat::Long),
            "2 years, 23 days (753 total days)"
        );
    }

    #[test]
    fn format_long_singular_units() {
        let diff = diff(d(2026, 1, 1), d(2026, 1, 2));
        assert_eq!(format_human(&diff, OutputFormat::Long), "1 day (1 total day)");
    }

    #[test]
    fn total_days_over_a_thousand_gets_comma_grouped() {
        // 21 years from 2005-07-08 to 2026-07-08 is 7670 total days.
        let diff = diff(d(2005, 7, 8), d(2026, 7, 8));
        assert_eq!(diff.total_days, 7670);
        assert_eq!(
            format_human(&diff, OutputFormat::Long),
            "21 years (7,670 total days)"
        );
        assert_eq!(format_human(&diff, OutputFormat::Short), "7,670 days");
    }

    #[test]
    fn comma_grouping_handles_various_magnitudes() {
        assert_eq!(format_with_commas(0), "0");
        assert_eq!(format_with_commas(7), "7");
        assert_eq!(format_with_commas(999), "999");
        assert_eq!(format_with_commas(1000), "1,000");
        assert_eq!(format_with_commas(7670), "7,670");
        assert_eq!(format_with_commas(1_234_567), "1,234,567");
        assert_eq!(format_with_commas(-1234), "-1,234");
    }
}
