//! Offset chunks (`"plus 2 weeks"`, `"-3 months"`, `"+2h"`, `"two days
//! ago"`) and applying them to a date-time.

use super::DateExprError;
use super::token::{LexToken, TokenKind};
use chrono::{Months, NaiveDateTime};

/// A calendar or clock unit that an offset can be expressed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TimeUnit {
    Minute,
    Hour,
    Day,
    Week,
    Month,
    Year,
}

/// Attempts to consume a single offset chunk (`[operator]? number unit
/// [ago]?`, or a self-contained compact token like `"+2w"`) from the
/// start of `tokens`. Returns the signed offset value, its unit, and how
/// many tokens were consumed. Returns `None` without side effects if
/// `tokens` doesn't start with a valid offset chunk, so the caller can
/// fall back to treating `tokens[0]` as part of the base date.
pub(super) fn try_consume(tokens: &[LexToken]) -> Option<(i64, TimeUnit, usize)> {
    if let Some(found) = one_unit(tokens) {
        return Some(found);
    }
    let (sign, mut idx) = leading_sign(tokens);

    // Compact shorthand, e.g. "+2w", "-3d", "1m", "1y", "+2h": already
    // fully resolved to a value+unit at lex time (see `token::classify`),
    // since it's a single self-contained token. Tried before the
    // spaced-out number+unit form since a bare "2w" isn't a plain
    // `Number` token and would otherwise fail that path anyway, but
    // checking it first avoids the wasted work.
    if let Some(TokenKind::CompactOffset(value, unit)) = tokens.get(idx).map(|t| t.kind) {
        idx += 1;
        let mut value = sign * value;
        if matches!(tokens.get(idx).map(|t| t.kind), Some(TokenKind::Ago)) {
            value = -value;
            idx += 1;
        }
        return Some((value, unit, idx));
    }

    let (number, consumed) = parse_number(&tokens[idx..])?;
    idx += consumed;

    let unit = match tokens.get(idx).map(|t| t.kind) {
        Some(TokenKind::Unit(u)) => u,
        _ => return None,
    };
    idx += 1;

    let mut value = sign * number;
    if matches!(tokens.get(idx).map(|t| t.kind), Some(TokenKind::Ago)) {
        value = -value;
        idx += 1;
    }

    Some((value, unit, idx))
}

/// "next week" / "last year": one unit forward or back.
fn one_unit(tokens: &[LexToken]) -> Option<(i64, TimeUnit, usize)> {
    match (tokens.first()?.kind, tokens.get(1)?.kind) {
        (TokenKind::Next, TokenKind::Unit(unit)) => Some((1, unit, 2)),
        (TokenKind::Prev, TokenKind::Unit(unit)) => Some((-1, unit, 2)),
        _ => None,
    }
}

/// The sign an offset starts with (`+`, `-`, or `in`, which is `+`), and
/// how many tokens it took.
fn leading_sign(tokens: &[LexToken]) -> (i64, usize) {
    match tokens.first().map(|t| (t.kind, t.raw.as_str())) {
        Some((TokenKind::Plus, _)) => (1, 1),
        Some((TokenKind::Minus, _)) => (-1, 1),
        Some((TokenKind::Word, "in")) if tokens.len() > 1 => (1, 1),
        _ => (1, 0),
    }
}

/// Parses a number at the start of `tokens`: a `Number` token alone, or a
/// `TensWord` (`"twenty"`..`"ninety"`) optionally combined with a
/// following `Number` in the 1-9 range (`"twenty"` + `"one"` -> 21, from
/// the two-word phrase `"twenty one"`; a hyphenated `"twenty-one"` is
/// already a single `Number(21)` token from the lexer). Returns the value
/// and how many tokens it consumed (1, or 2 for the combined case).
fn parse_number(tokens: &[LexToken]) -> Option<(i64, usize)> {
    match tokens.first().map(|t| t.kind) {
        Some(TokenKind::Number(n)) => Some((n, 1)),
        Some(TokenKind::TensWord(tens)) => {
            if let Some(TokenKind::Number(ones @ 1..=9)) = tokens.get(1).map(|t| t.kind) {
                Some((tens + ones, 2))
            } else {
                Some((tens, 1))
            }
        }
        _ => None,
    }
}

/// Applies a single signed offset to `dt`, using calendar-aware arithmetic
/// for months and years so that e.g. adding a month to January 31st lands
/// on a valid date instead of panicking or silently wrapping. Minutes,
/// hours, days, and weeks are exact `chrono::Duration` arithmetic.
pub(super) fn apply(
    dt: NaiveDateTime,
    value: i64,
    unit: TimeUnit,
) -> Result<NaiveDateTime, DateExprError> {
    match unit {
        TimeUnit::Minute => dt
            .checked_add_signed(chrono::Duration::minutes(value))
            .ok_or(DateExprError::DateOverflow),
        TimeUnit::Hour => dt
            .checked_add_signed(chrono::Duration::hours(value))
            .ok_or(DateExprError::DateOverflow),
        TimeUnit::Day => dt
            .checked_add_signed(chrono::Duration::days(value))
            .ok_or(DateExprError::DateOverflow),
        TimeUnit::Week => dt
            .checked_add_signed(chrono::Duration::weeks(value))
            .ok_or(DateExprError::DateOverflow),
        TimeUnit::Month => shift_months(dt, value),
        TimeUnit::Year => shift_months(dt, value * 12),
    }
}

/// Shifts `dt`'s date component by `months` (positive or negative),
/// clamping day-of-month overflow the way `chrono::Months` does (e.g.
/// Jan 31 + 1 month -> Feb 28/29), while leaving the time-of-day untouched.
fn shift_months(dt: NaiveDateTime, months: i64) -> Result<NaiveDateTime, DateExprError> {
    let new_date = if months >= 0 {
        dt.date().checked_add_months(Months::new(months as u32))
    } else {
        dt.date().checked_sub_months(Months::new((-months) as u32))
    };
    new_date
        .map(|d| d.and_time(dt.time()))
        .ok_or(DateExprError::DateOverflow)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date_expr::token::lex;
    use chrono::NaiveDate;

    fn dt(y: i32, m: u32, d: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, d)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap()
    }

    #[test]
    fn consumes_plus_word_number_unit() {
        let tokens = lex("plus 2 weeks");
        let (value, unit, consumed) = try_consume(&tokens).unwrap();
        assert_eq!((value, unit, consumed), (2, TimeUnit::Week, 3));
    }

    #[test]
    fn consumes_number_with_embedded_sign() {
        // "-3" is a single token (the lexer parses the embedded sign
        // directly via `i64::parse`), so this is 2 tokens consumed, not 3.
        let tokens = lex("-3 months");
        let (value, unit, consumed) = try_consume(&tokens).unwrap();
        assert_eq!((value, unit, consumed), (-3, TimeUnit::Month, 2));
    }

    #[test]
    fn consumes_standalone_minus_symbol_as_its_own_token() {
        // "-" with a space before the number is a distinct `Minus` token,
        // separate from the number that follows.
        let tokens = lex("- 3 months");
        let (value, unit, consumed) = try_consume(&tokens).unwrap();
        assert_eq!((value, unit, consumed), (-3, TimeUnit::Month, 3));
    }

    #[test]
    fn consumes_compact_shorthand() {
        let tokens = lex("+2h");
        let (value, unit, consumed) = try_consume(&tokens).unwrap();
        assert_eq!((value, unit, consumed), (2, TimeUnit::Hour, 1));
    }

    #[test]
    fn consumes_compound_number_word() {
        let tokens = lex("twenty one days");
        let (value, unit, consumed) = try_consume(&tokens).unwrap();
        assert_eq!((value, unit, consumed), (21, TimeUnit::Day, 3));
    }

    #[test]
    fn ago_negates_the_offset() {
        let tokens = lex("2 weeks ago");
        let (value, unit, consumed) = try_consume(&tokens).unwrap();
        assert_eq!((value, unit, consumed), (-2, TimeUnit::Week, 3));
    }

    #[test]
    fn non_offset_returns_none_without_consuming() {
        assert!(try_consume(&lex("today")).is_none());
        assert!(try_consume(&lex("2")).is_none()); // number with no unit
    }

    #[test]
    fn apply_month_clamps_day_overflow() {
        let jan_31 = dt(2026, 1, 31);
        assert_eq!(apply(jan_31, 1, TimeUnit::Month).unwrap(), dt(2026, 2, 28));
    }
}

#[cfg(test)]
mod proptests {
    use super::*;
    use chrono::NaiveDate;
    use proptest::prelude::*;

    fn arb_datetime() -> impl Strategy<Value = NaiveDateTime> {
        // Days capped at 28 so month/leap-year length never matters for
        // constructing the *starting* point — these properties are about
        // offset arithmetic, not calendar edge cases (which
        // `apply_month_clamps_day_overflow` above already covers
        // directly). Year kept well clear of chrono's representable
        // range boundary so +/- a few hundred years of offset can't
        // overflow.
        (2000i32..=2200, 1u32..=12, 1u32..=28, 0u32..24, 0u32..60).prop_map(|(y, m, d, h, mi)| {
            NaiveDate::from_ymd_opt(y, m, d)
                .unwrap()
                .and_hms_opt(h, mi, 0)
                .unwrap()
        })
    }

    proptest! {
        /// Minutes/hours/days/weeks are exact `chrono::Duration`
        /// arithmetic (no clamping), so applying an offset and then its
        /// exact negation is always a lossless round trip back to the
        /// starting date-time — unlike months/years, which clamp
        /// day-of-month overflow and so aren't invertible in general
        /// (e.g. Jan 31 + 1 month - 1 month = Feb 28, not Jan 31; see
        /// `apply_month_clamps_day_overflow`).
        #[test]
        fn exact_units_round_trip_through_offset_and_its_negation(
            start in arb_datetime(),
            n in 1i64..=1000,
            unit_idx in 0usize..4,
        ) {
            let unit = [TimeUnit::Minute, TimeUnit::Hour, TimeUnit::Day, TimeUnit::Week][unit_idx];
            let forward = apply(start, n, unit).unwrap();
            let back = apply(forward, -n, unit).unwrap();
            prop_assert_eq!(back, start);
        }

        /// Applying a positive month/year offset never moves the date
        /// backwards, and a negative one never moves it forwards — the
        /// clamping behavior changes *which* day of the target month you
        /// land on, never the direction of travel.
        #[test]
        fn month_and_year_offsets_move_in_the_expected_direction(
            start in arb_datetime(),
            n in 1i64..=100,
            is_year in any::<bool>(),
        ) {
            let unit = if is_year { TimeUnit::Year } else { TimeUnit::Month };
            prop_assert!(apply(start, n, unit).unwrap() >= start);
            prop_assert!(apply(start, -n, unit).unwrap() <= start);
        }
    }
}
