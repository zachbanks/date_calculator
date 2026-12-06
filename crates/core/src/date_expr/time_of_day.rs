//! Parsing a clock time in 24-hour or 12-hour form.

use chrono::NaiveTime;

/// Parses a time of day in 24-hour (`"14:30"`, `"14:30:00"`, `"1430"`),
/// 12-hour (`"2pm"`, `"2:30pm"`, `"2:30 pm"`, `"9p"`, `"930a"`, `"9 a.m."`),
/// military (`"2023hrs"`, `"0800h"`) form, or `noon` / `midnight`.
/// Whitespace anywhere in `s` is ignored, so `"2 pm"` and `"2pm"` are
/// equivalent.
pub(super) fn parse(s: &str) -> Option<NaiveTime> {
    let compact: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    match compact.as_str() {
        "" => return None,
        "noon" => return NaiveTime::from_hms_opt(12, 0, 0),
        "midnight" => return Some(NaiveTime::MIN),
        _ => {}
    }
    parse_12_hour(&compact)
        .or_else(|| parse_military_time(&compact))
        .or_else(|| parse_24_hour(&compact))
}

/// Whether `s` has a marker that suggests it's a time of day rather than a
/// date: a `:` separator, an am/pm suffix (`am`, `p`, `p.m.`), military-time
/// notation (see [`parse_military_time`]), or `noon` / `midnight`.
pub(super) fn looks_like_time(s: &str) -> bool {
    let compact: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains(':')
        || split_meridiem(&compact)
            .is_some_and(|(digits, _)| digits.ends_with(|c: char| c.is_ascii_digit()))
        || parse_military_time(&compact).is_some()
        || matches!(compact.as_str(), "noon" | "midnight")
}

/// Splits an am/pm suffix (`am`, `a`, `a.m.`, `pm`, `p`, `p.m.`) off `s`.
/// Returns the rest and whether it was pm.
fn split_meridiem(s: &str) -> Option<(&str, bool)> {
    for (suffix, pm) in [
        ("a.m.", false),
        ("p.m.", true),
        ("am", false),
        ("pm", true),
        ("a", false),
        ("p", true),
    ] {
        if let Some(rest) = s.strip_suffix(suffix) {
            return Some((rest, pm));
        }
    }
    None
}

/// Parses military-time notation: an unsigned 3-4 digit `HHMM` value
/// immediately followed by `hrs`, `hr`, or `h` — `"2023hrs"` -> 20:23,
/// `"0800h"` -> 08:00. This exists to disambiguate from the
/// compact-offset grammar's `NNhrs` = "+NN hours" (see
/// `super::token::classify`): the digit shape is what makes it
/// unambiguous — a small hour count like `"2h"`/`"24h"` is still an
/// offset (nobody writes military time as `"2hrs"` meaning 00:02), but
/// an unsigned value that's *also* a valid clock time (`"2023"`,
/// `"0800"`) is overwhelmingly more likely intended as one, since nobody
/// realistically offsets by "2023 hours".
pub(super) fn parse_military_time(s: &str) -> Option<NaiveTime> {
    let digits = s
        .strip_suffix("hrs")
        .or_else(|| s.strip_suffix("hr"))
        .or_else(|| s.strip_suffix('h'))?;
    if !is_bare_digit_time(digits) {
        return None;
    }
    parse_24_hour(digits)
}

/// Whether `s` is a plain 3-4 digit string with no separators or suffix at
/// all, e.g. `"0600"` or `"930"` — the shape [`parse_24_hour`] accepts for
/// bare-digit times, but ambiguous with a bare year on its own (see
/// `super::split_base_and_time`'s `had_offsets` gating).
pub(super) fn is_bare_digit_time(s: &str) -> bool {
    (s.len() == 3 || s.len() == 4) && s.chars().all(|c| c.is_ascii_digit())
}

/// Parses a 12-hour time like `"2pm"`, `"2:30pm"`, `"930p"`, `"12am"`
/// (midnight), or `"12pm"` (noon). `s` must have no whitespace and already
/// be lowercase.
fn parse_12_hour(s: &str) -> Option<NaiveTime> {
    let (digits, is_pm) = split_meridiem(s)?;
    let (hour_str, minute_str) = match digits.split_once(':') {
        Some((h, m)) => (h, m),
        // "930p": the last two digits are the minutes.
        None if digits.len() >= 3 => digits.split_at(digits.len() - 2),
        None => (digits, "0"),
    };
    if hour_str.is_empty() || !hour_str.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let hour: u32 = hour_str.parse().ok()?;
    let minute: u32 = minute_str.parse().ok()?;
    if !(1..=12).contains(&hour) || minute >= 60 {
        return None;
    }

    let hour24 = match (hour, is_pm) {
        (12, false) => 0,
        (12, true) => 12,
        (h, false) => h,
        (h, true) => h + 12,
    };
    NaiveTime::from_hms_opt(hour24, minute, 0)
}

/// Parses a 24-hour time like `"14:30"`, `"14:30:00"`, or bare digits
/// `"1430"`/`"930"`. `s` must have no whitespace.
fn parse_24_hour(s: &str) -> Option<NaiveTime> {
    if let Some((h, rest)) = s.split_once(':') {
        let mut parts = rest.split(':');
        let minute: u32 = parts.next()?.parse().ok()?;
        let second: u32 = match parts.next() {
            Some(sec_str) => sec_str.parse().ok()?,
            None => 0,
        };
        if parts.next().is_some() {
            return None;
        }
        let hour: u32 = h.parse().ok()?;
        return NaiveTime::from_hms_opt(hour, minute, second);
    }

    if (s.len() == 3 || s.len() == 4) && s.chars().all(|c| c.is_ascii_digit()) {
        let padded = if s.len() == 3 {
            format!("0{s}")
        } else {
            s.to_string()
        };
        let hour: u32 = padded[0..2].parse().ok()?;
        let minute: u32 = padded[2..4].parse().ok()?;
        return NaiveTime::from_hms_opt(hour, minute, 0);
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_24_hour_colon_and_bare_digit_forms() {
        assert_eq!(parse("14:30"), NaiveTime::from_hms_opt(14, 30, 0));
        assert_eq!(parse("14:30:45"), NaiveTime::from_hms_opt(14, 30, 45));
        assert_eq!(parse("1430"), NaiveTime::from_hms_opt(14, 30, 0));
        assert_eq!(parse("930"), NaiveTime::from_hms_opt(9, 30, 0));
    }

    #[test]
    fn parses_12_hour_forms_including_noon_and_midnight() {
        assert_eq!(parse("2pm"), NaiveTime::from_hms_opt(14, 0, 0));
        assert_eq!(parse("2:30pm"), NaiveTime::from_hms_opt(14, 30, 0));
        assert_eq!(parse("2 pm"), NaiveTime::from_hms_opt(14, 0, 0));
        assert_eq!(parse("12am"), NaiveTime::from_hms_opt(0, 0, 0));
        assert_eq!(parse("12pm"), NaiveTime::from_hms_opt(12, 0, 0));
    }

    #[test]
    fn rejects_out_of_range_and_malformed_times() {
        assert_eq!(parse("25:99"), None);
        assert_eq!(parse("13pm"), None);
        assert_eq!(parse(""), None);
        assert_eq!(parse("not a time"), None);
    }

    #[test]
    fn looks_like_time_requires_a_marker() {
        assert!(looks_like_time("2pm"));
        assert!(looks_like_time("14:30"));
        assert!(looks_like_time("2023hrs"));
        assert!(!looks_like_time("1400"));
        assert!(!looks_like_time("today"));
    }

    #[test]
    fn parses_military_time_notation() {
        assert_eq!(parse("2023hrs"), NaiveTime::from_hms_opt(20, 23, 0));
        assert_eq!(parse("0800h"), NaiveTime::from_hms_opt(8, 0, 0));
        assert_eq!(parse("800hr"), NaiveTime::from_hms_opt(8, 0, 0));
        assert_eq!(
            parse_military_time("2023hrs"),
            NaiveTime::from_hms_opt(20, 23, 0)
        );
    }

    #[test]
    fn military_time_rejects_short_or_out_of_range_values() {
        // Only 3-4 digit values are eligible — short hour counts like
        // "2h"/"24h" stay ordinary compact offsets, not military time.
        assert_eq!(parse_military_time("2h"), None);
        assert_eq!(parse_military_time("24h"), None);
        assert_eq!(parse_military_time("2599hrs"), None); // hour 25 invalid
    }

    #[test]
    fn bare_digit_time_shape_is_3_or_4_digits_only() {
        assert!(is_bare_digit_time("930"));
        assert!(is_bare_digit_time("1430"));
        assert!(!is_bare_digit_time("14"));
        assert!(!is_bare_digit_time("14300"));
        assert!(!is_bare_digit_time("14:30"));
    }
}
