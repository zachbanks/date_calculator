//! Calendar-aware difference between two date-times, plus human-readable
//! formatting of that difference.

use chrono::{Months, NaiveDateTime, NaiveTime};

/// The breakdown of the time span between two date-times.
///
/// The years/months/days/hours/minutes fields are a *calendar* breakdown
/// (like you'd count on a wall calendar and clock), not a division of
/// `total_days`. For example, Jan 1 to Mar 1 is "2 months, 0 days" even
/// though February has 28 or 29 days.
///
/// `hours`/`minutes` are only meaningful — and only ever shown by
/// [`format_human`] — when [`DateDiff::has_time`] is `true`, i.e. at least
/// one of the two original date-times had a non-midnight time of day.
/// Otherwise they're always `0` and the breakdown behaves exactly like a
/// pure date diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateDiff {
    pub years: i64,
    pub months: i64,
    pub days: i64,
    pub hours: i64,
    pub minutes: i64,
    /// Total whole days between the two date-times, regardless of
    /// calendar boundaries. Always non-negative.
    pub total_days: i64,
    /// Total whole hours, same basis as `total_days`.
    pub total_hours: i64,
    /// Total whole minutes, same basis as `total_days`.
    pub total_minutes: i64,
    /// Total whole seconds, same basis as `total_days`. This is the
    /// exact elapsed span with nothing discarded — the source for
    /// [`format_hms`]'s `HH:MM:SS` rendering.
    pub total_seconds: i64,
    /// Whether either input had a non-midnight time of day. Controls
    /// whether [`format_human`] shows hours/minutes at all.
    pub has_time: bool,
    /// `true` if the first date-time passed to [`diff`] is on or before
    /// the second. `false` means the two arguments were in reverse
    /// chronological order.
    pub in_order: bool,
}

/// Computes the calendar-aware difference between `start` and `end`.
///
/// Works regardless of which date-time is earlier; check
/// [`DateDiff::in_order`] to see whether `start` was in fact the earlier
/// of the two.
///
/// # Examples
///
/// ```
/// use chrono::NaiveDate;
/// use date_calculator::duration::diff;
///
/// let start = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap().and_hms_opt(0, 0, 0).unwrap();
/// let end = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap().and_hms_opt(0, 0, 0).unwrap();
/// let d = diff(start, end);
/// assert_eq!((d.years, d.months, d.days), (0, 2, 0));
/// ```
pub fn diff(start: NaiveDateTime, end: NaiveDateTime) -> DateDiff {
    let in_order = start <= end;
    let (from, to) = if in_order { (start, end) } else { (end, start) };

    let has_time = from.time() != NaiveTime::MIN || to.time() != NaiveTime::MIN;

    let total_duration = to - from;
    let total_days = total_duration.num_days();
    let total_hours = total_duration.num_hours();
    let total_minutes = total_duration.num_minutes();
    let total_seconds = total_duration.num_seconds();

    // Greedily add as many whole years, then whole months, as possible
    // without overshooting `to`; whatever's left is the day/hour/minute
    // remainder. This mirrors the intuitive "add months, then count
    // leftover time" mental model and, unlike a plain subtraction, never
    // needs a multi-level borrow (e.g. Jan 31 -> Mar 1 is unambiguously
    // "1 month, 1 day": Jan 31 + 1 month clamps to Feb 28, then 1 day to
    // Mar 1).
    let mut years = 0i64;
    let mut candidate = from;
    while let Some(next) = add_months(candidate, 12) {
        if next > to {
            break;
        }
        candidate = next;
        years += 1;
    }

    let mut months = 0i64;
    while let Some(next) = add_months(candidate, 1) {
        if next > to {
            break;
        }
        candidate = next;
        months += 1;
    }

    let remainder = to - candidate;
    let days = remainder.num_days();
    let hours = remainder.num_hours() % 24;
    let minutes = remainder.num_minutes() % 60;

    DateDiff {
        years,
        months,
        days,
        hours,
        minutes,
        total_days,
        total_hours,
        total_minutes,
        total_seconds,
        has_time,
        in_order,
    }
}

/// Renders the exact elapsed span as `HH:MM:SS`, e.g. `1 day, 7 hours` ->
/// `"31:00:00"`. `HH` is the *total* elapsed hours (not clamped to 24), so
/// it grows past two digits for spans over ~4 days rather than losing
/// precision.
///
/// # Examples
///
/// ```
/// use chrono::NaiveDate;
/// use date_calculator::duration::{diff, format_hms};
///
/// let start = NaiveDate::from_ymd_opt(2026, 7, 7).unwrap().and_hms_opt(16, 0, 0).unwrap();
/// let end = NaiveDate::from_ymd_opt(2026, 7, 8).unwrap().and_hms_opt(23, 0, 0).unwrap();
/// assert_eq!(format_hms(&diff(start, end)), "31:00:00");
/// ```
pub fn format_hms(d: &DateDiff) -> String {
    let hours = d.total_seconds / 3600;
    let minutes = (d.total_seconds % 3600) / 60;
    let seconds = d.total_seconds % 60;
    format!("{hours:02}:{minutes:02}:{seconds:02}")
}

/// Adds `months` (always non-negative here; only 1 or 12 are used by
/// [`diff`]'s greedy loop) to `dt`'s date component, clamping day-of-month
/// overflow the way `chrono::Months` does, while leaving the time of day
/// untouched.
fn add_months(dt: NaiveDateTime, months: i64) -> Option<NaiveDateTime> {
    dt.date()
        .checked_add_months(Months::new(months as u32))
        .map(|date| date.and_time(dt.time()))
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

/// Renders just the calendar-breakdown portion of a [`DateDiff`] — e.g.
/// `"6 months, 7 days"`, `"1 day, 7 hours, 9 minutes"`, `"same day"`, or
/// `"same moment"` — with no total figure attached. This is the
/// `Long`-format breakdown text; `Short` format has no separate
/// breakdown, only [`format_total`].
///
/// Split out from [`format_human`] so callers that want the total placed
/// elsewhere in their output (e.g. `main`, which prints it as a trailing
/// line after the Start/End echo rather than inline) can compose the two
/// pieces themselves.
pub fn format_breakdown(d: &DateDiff) -> String {
    let all_zero = d.years == 0
        && d.months == 0
        && d.days == 0
        && !(d.has_time && (d.hours > 0 || d.minutes > 0));

    if all_zero {
        return if d.has_time {
            "same moment".to_string()
        } else {
            "same day".to_string()
        };
    }

    let mut parts = Vec::new();
    if d.years > 0 {
        parts.push(unit_str(d.years, "year"));
    }
    if d.months > 0 {
        parts.push(unit_str(d.months, "month"));
    }
    if d.days > 0 || (parts.is_empty() && !d.has_time) {
        parts.push(unit_str(d.days, "day"));
    }
    if d.has_time {
        if d.hours > 0 {
            parts.push(unit_str(d.hours, "hour"));
        }
        if d.minutes > 0 || parts.is_empty() {
            parts.push(unit_str(d.minutes, "minute"));
        }
    }
    parts.join(", ")
}

/// Renders the trailing "total" figure for a [`DateDiff`] in the given
/// style, with no breakdown text attached: `"N total days"` for a pure
/// date diff in `Long` format, `"N days"` (or hours/minutes, see
/// [`total_for_display`]) for `Short`, or the exact `HH:MM:SS` elapsed
/// span (see [`format_hms`]) for a time-aware `Long` diff.
pub fn format_total(d: &DateDiff, format: OutputFormat) -> String {
    match format {
        OutputFormat::Short => {
            let (total_value, total_unit) = total_for_display(d);
            format!(
                "{} {}",
                format_with_commas(total_value),
                pluralize(total_value, total_unit)
            )
        }
        OutputFormat::Long => {
            if d.has_time {
                format_hms(d)
            } else {
                let (total_value, total_unit) = total_for_display(d);
                format!(
                    "{} total {}",
                    format_with_commas(total_value),
                    pluralize(total_value, total_unit)
                )
            }
        }
    }
}

/// Renders a [`DateDiff`] as a single human-readable string in the given
/// style: [`format_breakdown`] followed by [`format_total`] in
/// parentheses (`Long`), or just [`format_total`] alone (`Short`).
///
/// # Examples
///
/// ```
/// use chrono::NaiveDate;
/// use date_calculator::duration::{diff, format_human, OutputFormat};
///
/// let start = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap().and_hms_opt(0, 0, 0).unwrap();
/// let end = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap().and_hms_opt(0, 0, 0).unwrap();
/// assert_eq!(format_human(&diff(start, end), OutputFormat::Long), "same day (0 total days)");
/// ```
pub fn format_human(d: &DateDiff, format: OutputFormat) -> String {
    match format {
        OutputFormat::Short => format_total(d, format),
        OutputFormat::Long => format!("{} ({})", format_breakdown(d), format_total(d, format)),
    }
}

/// Picks the "total N units" figure for [`OutputFormat::Short`] (and, for
/// a non-time-aware diff, the [`OutputFormat::Long`] parenthetical too).
///
/// Not time-aware: always days, matching plain date-diff behavior
/// exactly regardless of value (e.g. "(1 total day)").
///
/// Time-aware: always hours (falling back to minutes only if the whole
/// span is under an hour) — never days, so e.g. Short output for a
/// 31-hour span is "31 hours", not the rounded-off "1 day". `Long`
/// output doesn't use this in the time-aware case at all — it shows the
/// exact `HH:MM:SS` span via `format_hms` instead.
fn total_for_display(d: &DateDiff) -> (i64, &'static str) {
    if !d.has_time {
        (d.total_days, "day")
    } else if d.total_hours != 0 {
        (d.total_hours, "hour")
    } else {
        (d.total_minutes, "minute")
    }
}

/// Formats `n` with comma grouping and a pluralized unit label, e.g.
/// `unit_str(7670, "day")` -> `"7,670 days"`.
fn unit_str(n: i64, singular: &str) -> String {
    format!("{} {}", format_with_commas(n), pluralize(n, singular))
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
/// `years`/`months`/`days`/`hours`/`minutes` rarely need it, but
/// `total_days` regularly does for multi-decade spans.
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
    use chrono::NaiveDate;

    fn d(y: i32, m: u32, day: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, day)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap()
    }

    fn dt(y: i32, m: u32, day: u32, hour: u32, minute: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, day)
            .unwrap()
            .and_hms_opt(hour, minute, 0)
            .unwrap()
    }

    #[test]
    fn same_date_is_zero() {
        let diff = diff(d(2026, 7, 8), d(2026, 7, 8));
        assert_eq!(
            (diff.years, diff.months, diff.days, diff.total_days),
            (0, 0, 0, 0)
        );
        assert!(diff.in_order);
        assert!(!diff.has_time);
    }

    #[test]
    fn simple_day_difference() {
        let diff = diff(d(2026, 7, 1), d(2026, 7, 8));
        assert_eq!(
            (diff.years, diff.months, diff.days, diff.total_days),
            (0, 0, 7, 7)
        );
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
        assert_eq!(
            format_human(&diff, OutputFormat::Long),
            "same day (0 total days)"
        );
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
        assert_eq!(
            format_human(&diff, OutputFormat::Long),
            "1 day (1 total day)"
        );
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

    // --- Time-aware diffs ---

    #[test]
    fn time_of_day_is_ignored_when_both_are_midnight() {
        let diff = diff(d(2026, 7, 1), d(2026, 7, 8));
        assert!(!diff.has_time);
        assert_eq!((diff.hours, diff.minutes), (0, 0));
    }

    #[test]
    fn has_time_true_if_either_side_has_a_time() {
        assert!(diff(dt(2026, 7, 1, 9, 0), d(2026, 7, 8)).has_time);
        assert!(diff(d(2026, 7, 1), dt(2026, 7, 8, 9, 0)).has_time);
    }

    #[test]
    fn hour_and_minute_breakdown() {
        // 2026-07-07 12:00 -> 2026-07-08 13:00 is 1 day, 1 hour.
        let diff = diff(dt(2026, 7, 7, 12, 0), dt(2026, 7, 8, 13, 0));
        assert_eq!(
            (diff.years, diff.months, diff.days, diff.hours, diff.minutes),
            (0, 0, 1, 1, 0)
        );
        assert_eq!(diff.total_hours, 25);
        // Long's parenthetical is the exact HH:MM:SS span for a
        // time-aware diff, not a rounded "total N" figure.
        assert_eq!(
            format_human(&diff, OutputFormat::Long),
            "1 day, 1 hour (25:00:00)"
        );
    }

    #[test]
    fn sub_day_span_shows_exact_hms_in_parenthetical() {
        let diff = diff(dt(2026, 7, 8, 13, 0), dt(2026, 7, 8, 15, 30));
        assert_eq!((diff.days, diff.hours, diff.minutes), (0, 2, 30));
        assert_eq!(
            format_human(&diff, OutputFormat::Long),
            "2 hours, 30 minutes (02:30:00)"
        );
        assert_eq!(format_human(&diff, OutputFormat::Short), "2 hours");
    }

    #[test]
    fn sub_hour_span_shows_exact_hms_in_parenthetical() {
        let diff = diff(dt(2026, 7, 8, 13, 0), dt(2026, 7, 8, 13, 30));
        assert_eq!((diff.hours, diff.minutes), (0, 30));
        assert_eq!(
            format_human(&diff, OutputFormat::Long),
            "30 minutes (00:30:00)"
        );
        assert_eq!(format_human(&diff, OutputFormat::Short), "30 minutes");
    }

    #[test]
    fn same_instant_with_time_is_same_moment() {
        let diff = diff(dt(2026, 7, 8, 13, 0), dt(2026, 7, 8, 13, 0));
        assert_eq!(
            format_human(&diff, OutputFormat::Long),
            "same moment (00:00:00)"
        );
    }

    #[test]
    fn exact_day_multiple_with_time_omits_zero_hours_minutes() {
        // Exactly 1 day apart even though both have a time-of-day set.
        // Breakdown still says "1 day" (hours/minutes are 0, so omitted),
        // but the parenthetical is the exact HH:MM:SS (time-aware), not
        // a "total days" figure.
        let diff = diff(dt(2026, 7, 7, 14, 0), dt(2026, 7, 8, 14, 0));
        assert_eq!((diff.days, diff.hours, diff.minutes), (1, 0, 0));
        assert_eq!(format_human(&diff, OutputFormat::Long), "1 day (24:00:00)");
    }

    // --- Exact HH:MM:SS ---

    #[test]
    fn format_hms_matches_yd_1600_td_2300_example() {
        // 1 day, 7 hours -> 31 total hours.
        let diff = diff(dt(2026, 7, 7, 16, 0), dt(2026, 7, 8, 23, 0));
        assert_eq!(format_hms(&diff), "31:00:00");
    }

    #[test]
    fn format_hms_sub_hour_span() {
        let diff = diff(dt(2026, 7, 8, 13, 0), dt(2026, 7, 8, 13, 30));
        assert_eq!(format_hms(&diff), "00:30:00");
    }

    #[test]
    fn format_hms_includes_seconds() {
        let start = NaiveDate::from_ymd_opt(2026, 7, 8)
            .unwrap()
            .and_hms_opt(13, 0, 0)
            .unwrap();
        let end = NaiveDate::from_ymd_opt(2026, 7, 8)
            .unwrap()
            .and_hms_opt(13, 30, 45)
            .unwrap();
        let diff = diff(start, end);
        assert_eq!(format_hms(&diff), "00:30:45");
    }

    #[test]
    fn format_hms_zero_is_all_zero() {
        let diff = diff(d(2026, 7, 8), d(2026, 7, 8));
        assert_eq!(format_hms(&diff), "00:00:00");
    }

    #[test]
    fn format_hms_multi_day_span_grows_past_two_digit_hours() {
        // 21 years apart -> total hours in the hundreds of thousands.
        let diff = diff(d(2005, 7, 8), d(2026, 7, 8));
        assert_eq!(format_hms(&diff), format!("{}:00:00", diff.total_hours));
    }
}

#[cfg(test)]
mod proptests {
    use super::*;
    use chrono::NaiveDate;
    use proptest::prelude::*;

    /// An arbitrary date-time within a comfortably chrono-representable
    /// range. Days are capped at 28 so every (year, month) combination is
    /// valid without needing to special-case month lengths / leap years
    /// in the strategy itself — that's not what these properties are
    /// about.
    fn arb_datetime() -> impl Strategy<Value = NaiveDateTime> {
        (
            1900i32..=2100,
            1u32..=12,
            1u32..=28,
            0u32..24,
            0u32..60,
            0u32..60,
        )
            .prop_map(|(y, m, d, h, mi, s)| {
                NaiveDate::from_ymd_opt(y, m, d)
                    .unwrap()
                    .and_hms_opt(h, mi, s)
                    .unwrap()
            })
    }

    proptest! {
        /// Swapping the two arguments to `diff` never changes the
        /// magnitude — only `in_order` flips (or stays true if equal).
        #[test]
        fn diff_magnitude_is_symmetric(a in arb_datetime(), b in arb_datetime()) {
            let forward = diff(a, b);
            let backward = diff(b, a);
            prop_assert_eq!(forward.years, backward.years);
            prop_assert_eq!(forward.months, backward.months);
            prop_assert_eq!(forward.days, backward.days);
            prop_assert_eq!(forward.hours, backward.hours);
            prop_assert_eq!(forward.minutes, backward.minutes);
            prop_assert_eq!(forward.total_seconds, backward.total_seconds);
            prop_assert_eq!(forward.in_order, a <= b);
            prop_assert_eq!(backward.in_order, b <= a);
        }

        /// `total_seconds` is never negative — `diff` always reports a
        /// magnitude, regardless of which argument is chronologically
        /// first.
        #[test]
        fn total_seconds_is_never_negative(a in arb_datetime(), b in arb_datetime()) {
            prop_assert!(diff(a, b).total_seconds >= 0);
        }

        /// `format_hms`'s "HH:MM:SS" always decomposes back to exactly
        /// `total_seconds` when read as hours*3600 + minutes*60 + seconds
        /// — i.e. it's a lossless, non-overlapping decomposition.
        #[test]
        fn format_hms_decomposes_exactly_to_total_seconds(a in arb_datetime(), b in arb_datetime()) {
            let d = diff(a, b);
            let rendered = format_hms(&d);
            let parts: Vec<i64> = rendered.split(':').map(|p| p.parse().unwrap()).collect();
            prop_assert_eq!(parts.len(), 3);
            let (hh, mm, ss) = (parts[0], parts[1], parts[2]);
            prop_assert!((0..60).contains(&mm));
            prop_assert!((0..60).contains(&ss));
            prop_assert_eq!(hh * 3600 + mm * 60 + ss, d.total_seconds);
        }

        /// The calendar breakdown (years/months/days/hours/minutes) is
        /// always non-negative, regardless of argument order.
        #[test]
        fn breakdown_fields_are_never_negative(a in arb_datetime(), b in arb_datetime()) {
            let d = diff(a, b);
            prop_assert!(d.years >= 0);
            prop_assert!(d.months >= 0);
            prop_assert!(d.days >= 0);
            prop_assert!(d.hours >= 0 && d.hours < 24);
            prop_assert!(d.minutes >= 0 && d.minutes < 60);
        }
    }
}
