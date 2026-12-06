//! Parsing an absolute date string (`"2026-07-08"`, `"07/08/2026"`,
//! `"July 8, 2026"`, `"8 July"`, a bare year, ...) via a tiered chain of
//! chrono format attempts, defaulting missing fields the way a calendar
//! app's "new event" date picker would.

use chrono::{Datelike, NaiveDate};

/// Tries a series of common date formats against `s`, first with an
/// explicit year and then, for formats that omit one, appending
/// `default_year`.
pub(super) fn parse(s: &str, default_year: i32) -> Option<NaiveDate> {
    // `s` arrives lowercased (from the lexer), but chrono's textual month
    // specifiers (%B/%b) expect title case, e.g. "July" rather than
    // "july". Title-casing is a no-op for purely numeric formats like
    // "2026-07-08".
    let titled = titlecase(s);
    if let Some(d) = with_year(&titled) {
        return Some(d);
    }
    if let Some(d) = without_year(&titled, default_year) {
        return Some(d);
    }

    // 3. Year and month, day omitted: defaults to the 1st. Only reached
    // once tier 2 has ruled out a month/day-no-year reading.
    const YEAR_MONTH: &[&str] = &["%Y-%m", "%Y/%m", "%m/%Y", "%m-%Y", "%B %Y", "%b %Y"];
    for fmt in YEAR_MONTH {
        if let Some(d) = parse_with_default_day(&titled, fmt) {
            return Some(normalize_short_year(d));
        }
    }

    // 4. Bare year, month and day both omitted: default to January 1st.
    // Same 2-digit windowing as tier 1 applies.
    parse_with_default_day(&titled, "%Y").map(normalize_short_year)
}

/// Tier 1: a full date with an explicit year. chrono's %Y accepts any number
/// of digits, so a 2-digit year like "28" parses literally as 28 AD;
/// `normalize_short_year` windows anything under 100 back to a sensible
/// 4-digit year (00-68 -> 2000s, 69-99 -> 1900s).
///
/// Every space-containing format here is gated on an exact token count:
/// chrono treats a space *in the format string* as matching zero or
/// more whitespace *in the input*, so without a guard, a format like
/// "%m/%d %Y" would also match a bare "04/2028" (1 token, meant for the
/// year+month tier) by grabbing 2 digits for %d and the rest for %Y
/// with no actual space needed between them — same trap as "%B %d %Y"
/// matching a bare "April 2028" (2 tokens, meant for the same tier).
/// Each space-containing format is only tried when the input actually
/// has that many separate tokens.
fn with_year(titled: &str) -> Option<NaiveDate> {
    const WITH_YEAR: &[&str] = &[
        "%Y-%m-%d",
        "%Y/%m/%d",
        "%m/%d/%Y",
        "%m-%d-%Y",
        "%m.%d.%Y",
        "%m/%d %Y",
        "%m-%d %Y",
        "%B %d, %Y",
        "%B %d %Y",
        "%b %d, %Y",
        "%b %d %Y",
        "%d %B %Y",
        "%d %b %Y",
    ];
    let word_count = titled.split_whitespace().count();
    for fmt in WITH_YEAR {
        let required_word_count = match *fmt {
            "%m/%d %Y" | "%m-%d %Y" => Some(2),
            "%B %d %Y" | "%b %d %Y" => Some(3),
            _ => None,
        };
        if required_word_count.is_some_and(|n| n != word_count) {
            continue;
        }
        // Year first only with a 4-digit year, so "4/1/28" stays April 1.
        if *fmt == "%Y/%m/%d" && titled.find('/') != Some(4) {
            continue;
        }
        if let Ok(d) = NaiveDate::parse_from_str(titled, fmt) {
            return Some(normalize_short_year(d));
        }
    }
    None
}

/// Tier 2: month and day, year omitted; defaults to `default_year`. Appends
/// it in whichever separator style matches the format being attempted.
/// Tried before tier 3 (year+month) because the two are structurally
/// ambiguous for bare numeric input — "03/05" could be March 5th or
/// March 2005 — and this tier's day-range check (1-31) is what
/// disambiguates: "04/2028" fails here (2028 isn't a valid day) and
/// falls through, while "03/05" succeeds here and stops.
fn without_year(titled: &str, default_year: i32) -> Option<NaiveDate> {
    let candidates: [(String, &str); 6] = [
        (format!("{titled}/{default_year}"), "%m/%d/%Y"),
        (format!("{titled}-{default_year}"), "%m-%d-%Y"),
        (format!("{titled} {default_year}"), "%B %d %Y"),
        (format!("{titled} {default_year}"), "%b %d %Y"),
        (format!("{titled} {default_year}"), "%d %B %Y"),
        (format!("{titled} {default_year}"), "%d %b %Y"),
    ];
    candidates
        .iter()
        .find_map(|(candidate, fmt)| NaiveDate::parse_from_str(candidate, fmt).ok())
}

/// Parses `s` against `fmt` allowing `%d` (day-of-month) to be absent from
/// both the format and thus the parsed result, in which case it defaults
/// to 1. Uses `chrono::format::Parsed` directly (rather than
/// `NaiveDate::parse_from_str`, which requires every date field to be
/// present) so a format like `"%Y-%m"` or bare `"%Y"` can still produce a
/// concrete date.
fn parse_with_default_day(s: &str, fmt: &str) -> Option<NaiveDate> {
    let mut parsed = chrono::format::Parsed::new();
    chrono::format::parse(&mut parsed, s, chrono::format::StrftimeItems::new(fmt)).ok()?;
    parsed.day.get_or_insert(1);
    parsed.month.get_or_insert(1);
    parsed.to_naive_date().ok()
}

/// The cutoff used to window a 2-digit year into a 4-digit one: `00`-`68`
/// map to `2000`-`2068`, `69`-`99` map to `1969`-`1999`. This mirrors the
/// common convention used by e.g. POSIX `strptime`'s `%y`.
const TWO_DIGIT_YEAR_PIVOT: i32 = 68;

/// If `date`'s year is a 2-digit-style value (`< 100`, meaning it was
/// almost certainly parsed from a 1-2 digit year string rather than a
/// genuine ancient date), windows it into the corresponding 4-digit year.
/// Otherwise returns `date` unchanged.
fn normalize_short_year(date: NaiveDate) -> NaiveDate {
    if date.year() >= 100 {
        return date;
    }
    let windowed_year = if date.year() <= TWO_DIGIT_YEAR_PIVOT {
        2000 + date.year()
    } else {
        1900 + date.year()
    };
    date.with_year(windowed_year).unwrap_or(date)
}

/// Capitalizes the first letter of each whitespace-separated word.
fn titlecase(s: &str) -> String {
    s.split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn full_date_forms() {
        assert_eq!(parse("2026-07-08", 2026), Some(d(2026, 7, 8)));
        assert_eq!(parse("07/08/2026", 2026), Some(d(2026, 7, 8)));
        assert_eq!(parse("march 5, 2020", 2026), Some(d(2020, 3, 5)));
    }

    #[test]
    fn missing_year_uses_default_year() {
        assert_eq!(parse("03/05", 2026), Some(d(2026, 3, 5)));
        assert_eq!(parse("march 5", 2026), Some(d(2026, 3, 5)));
        assert_eq!(parse("5 march", 2026), Some(d(2026, 3, 5)));
    }

    #[test]
    fn slash_or_dash_date_with_space_separated_year() {
        // "12/17 2023": a natural way to type a slash date followed by
        // its year with a space instead of a third slash — previously
        // unrecognized (only "12/17/2023", all-slash, worked).
        assert_eq!(parse("12/17 2023", 2026), Some(d(2023, 12, 17)));
        assert_eq!(parse("12-17 2023", 2026), Some(d(2023, 12, 17)));
    }

    #[test]
    fn space_separated_year_format_does_not_hijack_year_month_tier() {
        // "04/2028" (1 token, no space) must still mean April 2028 via
        // the year+month tier, not get misread by the new space-gated
        // "%m/%d %Y" format exploiting chrono's zero-width space match.
        assert_eq!(parse("04/2028", 2026), Some(d(2028, 4, 1)));
        assert_eq!(parse("04-2028", 2026), Some(d(2028, 4, 1)));
    }

    #[test]
    fn two_digit_year_is_windowed() {
        assert_eq!(parse("4/1/28", 2026), Some(d(2028, 4, 1)));
        assert_eq!(parse("07/08/99", 2026), Some(d(1999, 7, 8)));
    }

    #[test]
    fn year_month_defaults_day_to_first() {
        assert_eq!(parse("2028-04", 2026), Some(d(2028, 4, 1)));
        assert_eq!(parse("april 2028", 2026), Some(d(2028, 4, 1)));
    }

    #[test]
    fn bare_year_defaults_to_january_first() {
        assert_eq!(parse("1998", 2026), Some(d(1998, 1, 1)));
        assert_eq!(parse("28", 2026), Some(d(2028, 1, 1)));
    }

    #[test]
    fn year_first_slash_and_dotted_dates() {
        assert_eq!(parse("2026/12/25", 2020), Some(d(2026, 12, 25)));
        assert_eq!(parse("12.25.2026", 2020), Some(d(2026, 12, 25)));
        assert_eq!(parse("1.5.27", 2020), Some(d(2027, 1, 5)));
    }

    #[test]
    fn unparseable_input_is_none() {
        assert_eq!(parse("not a date", 2026), None);
    }
}

#[cfg(test)]
mod proptests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// Any valid calendar date, formatted as ISO `YYYY-MM-DD` and fed
        /// back through the parser, round-trips exactly — tier 1 (full
        /// date with explicit year) should always win over the later,
        /// more permissive tiers for a fully-specified date. `default_year`
        /// is intentionally a different value than the date's own year,
        /// to confirm the explicit year in the string is what's used, not
        /// the default.
        #[test]
        fn iso_date_round_trips(y in 100i32..=9999, m in 1u32..=12, d in 1u32..=28, default_year in 100i32..=9999) {
            let date = NaiveDate::from_ymd_opt(y, m, d).unwrap();
            let s = date.format("%Y-%m-%d").to_string();
            prop_assert_eq!(parse(&s, default_year), Some(date));
        }

        /// A bare year (>= 100, so it's unambiguously not subject to
        /// 2-digit windowing) always resolves to January 1st of that year.
        #[test]
        fn bare_year_always_becomes_january_first(y in 100i32..=9999, default_year in 100i32..=9999) {
            let s = y.to_string();
            let expected = NaiveDate::from_ymd_opt(y, 1, 1).unwrap();
            prop_assert_eq!(parse(&s, default_year), Some(expected));
        }

        /// A 2-digit year always windows into 2000-2068 or 1969-1999 —
        /// never taken literally as a < 100 AD year.
        #[test]
        fn two_digit_year_always_windows_into_4_digits(y in 0i32..100, default_year in 100i32..=9999) {
            let s = format!("{y:02}");
            let result = parse(&s, default_year).unwrap();
            prop_assert!(result.year() >= 1969);
            let expected = if y <= TWO_DIGIT_YEAR_PIVOT { 2000 + y } else { 1900 + y };
            prop_assert_eq!(result.year(), expected);
        }

        /// A slash (or dash) date followed by a space-separated year
        /// round-trips exactly, same as the all-slash "%m/%d/%Y" form.
        #[test]
        fn space_separated_slash_date_round_trips(y in 100i32..=9999, m in 1u32..=12, d in 1u32..=28, default_year in 100i32..=9999) {
            let date = NaiveDate::from_ymd_opt(y, m, d).unwrap();
            let slash = format!("{m:02}/{d:02} {y}");
            prop_assert_eq!(parse(&slash, default_year), Some(date));
            let dash = format!("{m:02}-{d:02} {y}");
            prop_assert_eq!(parse(&dash, default_year), Some(date));
        }
    }
}
