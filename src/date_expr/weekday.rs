//! Day-of-week keywords (`"wed"`, `"next fri"`, `"last mon"`, ...).

use super::token::{LexToken, TokenKind};
use chrono::{Datelike, NaiveDate, Weekday};

/// Maps a day-of-week word or abbreviation to a [`chrono::Weekday`]. Used
/// once, at lex time, by [`super::token::classify`] — everywhere else in
/// the grammar matches on the already-classified `TokenKind::Weekday`
/// instead of re-parsing the raw word.
///
/// Full names, common abbreviations, and (where unambiguous) a single
/// letter: `m`/`t`/`w`/`r`/`f` for Mon-Fri (`r` for thu**r**sday, since
/// `t` is Tuesday), `sa`/`su` for Sat/Sun (a single `s` would be
/// ambiguous between them). Case is irrelevant since callers always pass
/// already-lowercased words.
pub(super) fn parse_weekday_word(word: &str) -> Option<Weekday> {
    use Weekday::*;
    match word {
        "monday" | "mon" | "m" => Some(Mon),
        "tuesday" | "tues" | "tue" | "tu" | "t" => Some(Tue),
        "wednesday" | "weds" | "wed" | "w" => Some(Wed),
        "thursday" | "thurs" | "thur" | "thu" | "r" => Some(Thu),
        "friday" | "fri" | "f" => Some(Fri),
        "saturday" | "sat" | "sa" => Some(Sat),
        "sunday" | "sun" | "su" => Some(Sun),
        _ => None,
    }
}

/// Number of days from `from` forward to the next occurrence of `target`,
/// strictly in the future (1-7, never 0 — so if `from` is itself `target`,
/// this returns 7, not 0). Matches "next Wednesday" meaning the coming
/// Wednesday even when today is already Wednesday.
fn days_until_next(from: Weekday, target: Weekday) -> i64 {
    let diff = (target.num_days_from_monday() as i64 - from.num_days_from_monday() as i64)
        .rem_euclid(7);
    if diff == 0 { 7 } else { diff }
}

/// Number of days back from `from` to the most recent occurrence of
/// `target`, strictly in the past (1-7, never 0), mirroring
/// [`days_until_next`] for "previous"/"last".
fn days_since_prev(from: Weekday, target: Weekday) -> i64 {
    let diff = (from.num_days_from_monday() as i64 - target.num_days_from_monday() as i64)
        .rem_euclid(7);
    if diff == 0 { 7 } else { diff }
}

/// Resolves a bare day-of-week base — `[weekday]` (next occurrence, since
/// no modifier was given) or `[next|prev, weekday]` — into a concrete
/// date. Returns `None` if `tokens` doesn't match one of these two
/// shapes, so the caller falls back to normal keyword/absolute-date
/// parsing (this also covers the word not being a weekday at all, and a
/// dangling `next`/`prev` with nothing valid following it).
pub(super) fn resolve_base(tokens: &[LexToken], today: NaiveDate) -> Option<NaiveDate> {
    match tokens {
        [t] => {
            let TokenKind::Weekday(target) = t.kind else {
                return None;
            };
            Some(today + chrono::Duration::days(days_until_next(today.weekday(), target)))
        }
        [modifier, t] => {
            let TokenKind::Weekday(target) = t.kind else {
                return None;
            };
            match modifier.kind {
                TokenKind::Next => {
                    Some(today + chrono::Duration::days(days_until_next(today.weekday(), target)))
                }
                TokenKind::Prev => {
                    Some(today - chrono::Duration::days(days_since_prev(today.weekday(), target)))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date_expr::token::lex;

    fn wed_2026_07_08() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 7, 8).unwrap()
    }

    #[test]
    fn parse_weekday_word_covers_full_names_and_abbreviations() {
        assert_eq!(parse_weekday_word("wednesday"), Some(Weekday::Wed));
        assert_eq!(parse_weekday_word("wed"), Some(Weekday::Wed));
        assert_eq!(parse_weekday_word("w"), Some(Weekday::Wed));
        assert_eq!(parse_weekday_word("not-a-day"), None);
    }

    #[test]
    fn bare_weekday_is_next_occurrence_even_on_a_match() {
        let tokens = lex("wed");
        assert_eq!(
            resolve_base(&tokens, wed_2026_07_08()),
            Some(NaiveDate::from_ymd_opt(2026, 7, 15).unwrap())
        );
    }

    #[test]
    fn next_and_prev_modifiers() {
        assert_eq!(
            resolve_base(&lex("next fri"), wed_2026_07_08()),
            Some(NaiveDate::from_ymd_opt(2026, 7, 10).unwrap())
        );
        assert_eq!(
            resolve_base(&lex("last fri"), wed_2026_07_08()),
            Some(NaiveDate::from_ymd_opt(2026, 7, 3).unwrap())
        );
        assert_eq!(
            resolve_base(&lex("prev fri"), wed_2026_07_08()),
            Some(NaiveDate::from_ymd_opt(2026, 7, 3).unwrap())
        );
        assert_eq!(
            resolve_base(&lex("previous fri"), wed_2026_07_08()),
            Some(NaiveDate::from_ymd_opt(2026, 7, 3).unwrap())
        );
    }

    #[test]
    fn non_weekday_shapes_return_none() {
        assert_eq!(resolve_base(&lex("today"), wed_2026_07_08()), None);
        assert_eq!(resolve_base(&lex("april 2028"), wed_2026_07_08()), None);
        assert_eq!(resolve_base(&lex("next"), wed_2026_07_08()), None);
    }
}
