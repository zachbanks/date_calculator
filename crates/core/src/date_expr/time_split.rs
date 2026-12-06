//! Splitting an expression's words into a date part and a time part.

use super::aliases::KeywordAliases;
use super::join_raw;
use super::time_of_day;
use super::token::{LexToken, TokenKind};

/// What the split needs to know beyond the words themselves.
pub(super) struct Rules<'a> {
    pub aliases: &'a KeywordAliases,
    /// The expression had an offset chunk (`+2d`), so a lone leftover
    /// `0600` is a time, not a year.
    pub had_offsets: bool,
    /// `Some(reference year)` when bare digits (`0900`, `2100`) are times
    /// unless they read as a year within 50 years of the reference.
    pub bare_times: Option<i32>,
}

/// Splits `tokens` into a date part and an optional time-of-day part.
///
/// An `at`/`@` token splits explicitly: the date before, the time after
/// (either may be empty). Otherwise, in order:
///
/// - The whole sequence is one time (`9:30 pm`, `noon`): today at it.
/// - The last one or two tokens are a time after the date. Any date may
///   precede a marked time (`:`, am/pm, `9p`, `2023hrs`, `noon`), because no
///   date ends in those. Bare digits (`1600`) need a keyword or weekday base
///   (`yd 1600`), or the `bare_times` rule, since `April 2028` is a date.
/// - The first one or two tokens are a marked time before the date
///   (`9a tom`, `9 pm fri`), or bare digits under `bare_times` (`0900 tom`).
pub(super) fn split(tokens: &[LexToken], rules: &Rules) -> (Vec<LexToken>, Vec<LexToken>) {
    if let Some(pos) = tokens.iter().position(|t| t.kind == TokenKind::At) {
        return (tokens[..pos].to_vec(), tokens[pos + 1..].to_vec());
    }
    if !tokens.is_empty() && is_whole_time(&join_raw(tokens), rules) {
        return (Vec::new(), tokens.to_vec());
    }
    for k in 1..=2.min(tokens.len().saturating_sub(1)) {
        let (base, time) = tokens.split_at(tokens.len() - k);
        if is_trailing_time(base, &join_raw(time), rules) {
            return (base.to_vec(), time.to_vec());
        }
    }
    for k in 1..=2.min(tokens.len().saturating_sub(1)) {
        let (time, base) = tokens.split_at(k);
        let text = join_raw(time);
        if is_marked_time(&text) || (k == 1 && is_clock_digits(&text, rules)) {
            return (base.to_vec(), time.to_vec());
        }
    }
    (tokens.to_vec(), Vec::new())
}

fn is_whole_time(text: &str, rules: &Rules) -> bool {
    is_marked_time(text)
        || (rules.had_offsets
            && time_of_day::is_bare_digit_time(text)
            && time_of_day::parse(text).is_some())
        || is_clock_digits(text, rules)
}

fn is_trailing_time(base: &[LexToken], text: &str, rules: &Rules) -> bool {
    let simple_base = match base {
        [t] => rules.aliases.get(&t.raw).is_some() || matches!(t.kind, TokenKind::Weekday(_)),
        [modifier, t] => {
            matches!(modifier.kind, TokenKind::Next | TokenKind::Prev)
                && matches!(t.kind, TokenKind::Weekday(_))
        }
        _ => false,
    };
    (simple_base && time_of_day::parse(text).is_some())
        || is_marked_time(text)
        || is_clock_digits(text, rules)
}

/// A time with a marker no date has: `:`, am/pm, `hrs`, `noon`.
fn is_marked_time(text: &str) -> bool {
    time_of_day::looks_like_time(text) && time_of_day::parse(text).is_some()
}

/// Bare digits that are a time under the `bare_times` rule: `0900`,
/// `930`, `2100`, but not `2030` (a nearby year).
fn is_clock_digits(text: &str, rules: &Rules) -> bool {
    let Some(year) = rules.bare_times else {
        return false;
    };
    if !time_of_day::is_bare_digit_time(text) || time_of_day::parse(text).is_none() {
        return false;
    }
    let near_year = text.len() == 4
        && !text.starts_with('0')
        && text
            .parse::<i32>()
            .is_ok_and(|n| (year - 50..=year + 50).contains(&n));
    !near_year
}
