//! Parsing of human-readable date (and optionally time) expressions.
//!
//! This module turns a free-form string like `"today"`, `"2026-01-01"`,
//! `"today plus 2 weeks"`, `"yesterday at 1200"`, or `"td @ 1pm + 2 hours"`
//! into a concrete [`chrono::NaiveDateTime`].
//!
//! ## Architecture
//!
//! Parsing happens in two stages:
//!
//! 1. **Lex** ([`token`]): every whitespace-separated word is classified
//!    exactly once into a typed [`token::TokenKind`] — operator, unit,
//!    weekday, `next`/`prev` modifier, compact offset, number, or a plain
//!    `Word` fallback for anything else (keyword candidates, absolute-date
//!    fragments, ambiguous bare-digit tokens). This is what earlier
//!    versions of this module didn't do: offset-ness, weekday-ness, and
//!    so on used to each be re-derived independently, by re-parsing the
//!    same raw string, in every place that needed to know. Now there's
//!    one classification, used everywhere.
//! 2. **Parse** (this module + [`weekday`], [`offset`], [`absolute_date`],
//!    [`time_of_day`]): the classified token stream is consumed by a
//!    small grammar, described piece by piece below.
//!
//! ## Grammar
//!
//! An expression is made of up to three independent pieces, which may be
//! interleaved in any order:
//!
//! 1. Zero or more **offset chunks**, e.g. `"plus 2 weeks"`, `"-3 months"`,
//!    `"two days ago"`, `"+2 hours"`, or compact shorthand like
//!    `"+2w"`/`"-3d"`/`"1m"`/`"1y"`/`"+2h"`. Each chunk is
//!    `[operator]? number unit [ago]?`, or a single glued token
//!    `[+-]?number[dwmyh]`. Extracted first, from anywhere in the token
//!    stream (see [`offset::try_consume`]), leaving a "base" token
//!    sequence behind.
//! 2. A **base date**, which is either a relative keyword, a day of the
//!    week (optionally with `next`/`prev`/`previous`/`last`), or an
//!    absolute date (`2026-07-08`, `07/08/2026`, `July 8, 2026`,
//!    `8 July`, ...). If the base is omitted entirely, it defaults to
//!    the reference date (normally "today"). If an absolute date omits
//!    the year, the reference date's year is used.
//!
//!    A bare day-of-week word or abbreviation (`"wed"`, `"w"`,
//!    `"wednesday"`) means the *next* occurrence of that day — strictly
//!    in the future, even if today already is that day — since no
//!    `next`/`prev` was given. `"next wed"` is the same; `"prev wed"`/
//!    `"previous wed"`/`"last wed"` instead mean the most recent past
//!    occurrence. See [`weekday::parse_weekday_word`] for the full
//!    abbreviation table.
//! 3. An optional **time of day**, introduced by `at` or `@`
//!    (`"yesterday at 1200"`, `"td @ 1pm"`), in 24-hour (`14:30`, `1430`)
//!    or 12-hour (`2pm`, `2:30pm`, `2:30 PM`) form. If omitted, the time
//!    defaults to midnight (except a bare `"now"` base, which carries the
//!    reference's actual time of day — see [`parse_date_expr`]'s docs). A
//!    time with no date at all (`"1pm"` alone, recognized by its
//!    `am`/`pm` suffix or `:` separator) implies today's date. A single
//!    keyword or weekday immediately followed by a bare time needs no
//!    connector at all (`"yd 1600"`, `"td 2300"`, `"last tue 1500"`) —
//!    safe because a keyword/weekday is one unambiguous token, unlike a
//!    two-part absolute date such as `"April 2028"`. An ISO-8601-style
//!    `T` glues a date directly to a time with no space at all
//!    (`"12/10T1234"`, `"2025-12-01T12:23:23"`) — handled at the lexer
//!    level ([`token::lex`]), which expands it into a date fragment, a
//!    synthetic `at` connector, and a time fragment, so it reuses this
//!    same connector-based splitting rather than needing its own case
//!    here.
//!
//! Relative keywords resolve through [`KeywordAliases`], which comes
//! pre-populated with built-ins (`today`/`now`/`td`,
//! `yesterday`/`yest`/`yd`, `tomorrow`/`tmrw`/`tm`) and can be extended
//! with user-defined aliases loaded from a config file (see
//! the `dcalc` crate's config module).
//!
//! Offsets are applied to the base date/time in the order they appear.

mod absolute_date;
mod aliases;
mod offset;
mod split;
mod time_of_day;
mod token;
mod weekday;

pub use aliases::{KeywordAliases, RelativeDay};
pub use split::choose_split;

use crate::zone::{NonexistentLocalTime, Zone, ZoneTable, looks_like_zone};
use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use chrono_tz::Tz;
use std::fmt;
use token::{LexToken, TokenKind, lex};

/// Errors that can occur while parsing a date expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DateExprError {
    /// The base date portion of the expression could not be understood.
    UnrecognizedDate(String),
    /// The time-of-day portion (after `at`/`@`) could not be understood.
    UnrecognizedTime(String),
    /// An offset (e.g. adding months) pushed the date outside the range
    /// `chrono` can represent.
    DateOverflow,
    /// A word in the zone position isn't a known zone abbreviation, IANA
    /// name or UTC offset. Never guessed.
    UnknownZone(String),
    /// A zone was given on an expression with no time of day. Date-only
    /// expressions are floating calendar dates.
    ZoneWithoutTime(String),
    /// The wall-clock time doesn't exist in the written zone (skipped by
    /// a daylight saving change).
    NonexistentTime(NonexistentLocalTime),
}

impl fmt::Display for DateExprError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DateExprError::UnrecognizedDate(s) => {
                write!(f, "could not parse \"{s}\" as a date")
            }
            DateExprError::UnrecognizedTime(s) => {
                write!(f, "could not parse \"{s}\" as a time of day")
            }
            DateExprError::DateOverflow => {
                write!(f, "date arithmetic overflowed the representable range")
            }
            DateExprError::UnknownZone(z) => write!(f, "unknown time zone \"{z}\""),
            DateExprError::ZoneWithoutTime(z) => write!(
                f,
                "time zone \"{z}\" needs a time of day (date-only values have no zone)"
            ),
            DateExprError::NonexistentTime(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for DateExprError {}

/// Parses a human-readable date (and optional time) expression relative to
/// `reference`, which stands in for the actual current moment (date and
/// time of day).
///
/// `reference`'s date supplies "today" (and the default year for absolute
/// dates that omit one); its time of day supplies what `"now"` resolves
/// to when used bare, with no explicit time attached. Passing an explicit
/// reference (rather than always calling [`chrono::Local::now`]
/// internally) keeps this function pure and easy to unit test. When no
/// time of day is given in `input` and the base isn't a bare `"now"`, the
/// result defaults to midnight.
///
/// # Examples
///
/// ```
/// use chrono::NaiveDate;
/// use datekit_core::date_expr::parse_date_expr;
///
/// let reference = NaiveDate::from_ymd_opt(2026, 7, 8).unwrap().and_hms_opt(9, 15, 0).unwrap();
/// assert_eq!(
///     parse_date_expr("today plus 2 weeks", reference).unwrap(),
///     NaiveDate::from_ymd_opt(2026, 7, 22).unwrap().and_hms_opt(0, 0, 0).unwrap()
/// );
/// assert_eq!(
///     parse_date_expr("today at 2pm", reference).unwrap(),
///     NaiveDate::from_ymd_opt(2026, 7, 8).unwrap().and_hms_opt(14, 0, 0).unwrap()
/// );
/// // Bare "now" (no explicit time) carries `reference`'s actual time of day.
/// assert_eq!(parse_date_expr("now", reference).unwrap(), reference);
/// ```
///
/// Uses only the built-in keyword aliases. To also honor user-defined
/// aliases (e.g. from a config file), use [`parse_date_expr_with_aliases`].
pub fn parse_date_expr(
    input: &str,
    reference: NaiveDateTime,
) -> Result<NaiveDateTime, DateExprError> {
    parse_date_expr_with_aliases(input, reference, &KeywordAliases::default())
}

/// Returns whether `input` contains at least one recognized date/time
/// offset chunk, such as `"+10w"`, `"minus 3 days"`, or `"+2 hours"`.
///
/// The CLI uses this only to decide whether to show a `Projected:` target
/// line. Parsing itself still goes through [`parse_date_expr_with_aliases`].
pub fn contains_offset(input: &str) -> bool {
    let tokens = lex(input);
    let mut i = 0;

    while i < tokens.len() {
        if offset::try_consume(&tokens[i..]).is_some() {
            return true;
        }
        i += 1;
    }

    false
}

/// Like [`parse_date_expr`], but resolves relative keywords through a
/// caller-supplied [`KeywordAliases`] table instead of just the built-ins.
pub fn parse_date_expr_with_aliases(
    input: &str,
    reference: NaiveDateTime,
    aliases: &KeywordAliases,
) -> Result<NaiveDateTime, DateExprError> {
    resolve(input, reference, aliases).map(|(dt, _)| dt)
}

/// Parses `input` with no zone support. Returns the date-time and
/// whether the expression carried an explicit time of day.
fn resolve(
    input: &str,
    reference: NaiveDateTime,
    aliases: &KeywordAliases,
) -> Result<(NaiveDateTime, bool), DateExprError> {
    let tokens = lex(input);

    let mut offsets = Vec::new();
    let mut base_tokens: Vec<LexToken> = Vec::new();

    let mut i = 0;
    while i < tokens.len() {
        if let Some((value, unit, consumed)) = offset::try_consume(&tokens[i..]) {
            offsets.push((value, unit));
            i += consumed;
        } else {
            base_tokens.push(tokens[i].clone());
            i += 1;
        }
    }

    let (date_tokens, time_tokens) =
        split_base_and_time(&base_tokens, aliases, !offsets.is_empty());

    let date = if let Some(d) = weekday::resolve_base(&date_tokens, reference.date()) {
        d
    } else {
        let date_str = join_raw(&date_tokens);
        parse_base_date(&date_str, reference.date(), aliases)?
    };

    let time = if !time_tokens.is_empty() {
        let time_str = join_raw(&time_tokens);
        time_of_day::parse(&time_str)
            .ok_or_else(|| DateExprError::UnrecognizedTime(time_str.clone()))?
    } else if is_bare_now(&date_tokens) {
        // Bare "now" with no explicit time: carry the actual current time
        // of day from `reference`, rather than defaulting to midnight
        // like every other keyword/date.
        reference.time()
    } else {
        NaiveTime::MIN
    };

    let mut dt = date.and_time(time);

    for (value, unit) in offsets {
        dt = offset::apply(dt, value, unit)?;
    }

    Ok((dt, !time_tokens.is_empty()))
}

/// The lookup tables a zone-aware parse needs: keyword aliases and zone
/// abbreviations. Both start with the built-ins.
#[derive(Clone, Debug, Default)]
pub struct ParseContext {
    pub aliases: KeywordAliases,
    pub zones: ZoneTable,
}

/// A parsed expression: wall-clock time, whether a time of day was
/// involved, and the zone it was written in.
///
/// With no zone the value is floating: a calendar date (and time) read in
/// whatever the home zone is. With a zone, `local` is the wall-clock
/// time in that zone, so the original can be shown and re-edited.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedExpr {
    pub local: NaiveDateTime,
    /// An explicit time, a bare `now`, or an hour/minute offset.
    pub has_time: bool,
    pub zone: Option<Zone>,
}

impl ParsedExpr {
    /// The UTC instant this value names, reading a floating value in
    /// `home`. A floating time skipped by daylight saving moves forward.
    pub fn instant(&self, home: Tz) -> Result<DateTime<Utc>, DateExprError> {
        match &self.zone {
            Some(zone) => zone
                .to_utc(self.local)
                .map_err(DateExprError::NonexistentTime),
            None => Ok(crate::zone::local_to_utc_lenient(home, self.local)),
        }
    }

    /// The wall-clock time of this value in `home`. Floating values are
    /// returned unchanged, so a date-only value never shifts.
    pub fn in_home(&self, home: Tz) -> Result<NaiveDateTime, DateExprError> {
        match &self.zone {
            Some(_) => Ok(self.instant(home)?.with_timezone(&home).naive_local()),
            None => Ok(self.local),
        }
    }
}

/// Parses `input` like [`parse_date_expr_with_aliases`], plus an
/// optional time zone written after the time of day: an abbreviation
/// (`9pm PST`), an IANA name (`td @ 1400 America/Los_Angeles`) or a UTC
/// offset (`9pm UTC-8`).
///
/// A zone needs an explicit time of day. An all-caps or IANA-style word
/// that isn't a known zone is reported as [`DateExprError::UnknownZone`].
///
/// # Examples
///
/// ```
/// use chrono::NaiveDate;
/// use datekit_core::date_expr::{parse_expr, ParseContext};
///
/// let reference = NaiveDate::from_ymd_opt(2026, 7, 8).unwrap().and_hms_opt(0, 0, 0).unwrap();
/// let parsed = parse_expr("9pm PST", reference, &ParseContext::default()).unwrap();
/// assert_eq!(parsed.zone.unwrap().label(), "PST");
/// assert_eq!(parsed.local.to_string(), "2026-07-08 21:00:00");
/// ```
pub fn parse_expr(
    input: &str,
    reference: NaiveDateTime,
    ctx: &ParseContext,
) -> Result<ParsedExpr, DateExprError> {
    let normalized = input.replace(',', " ");
    let words: Vec<&str> = normalized.split_whitespace().collect();

    let zone_positions: Vec<usize> = (1..words.len())
        .filter(|&i| ctx.zones.parse(words[i]).is_some())
        .collect();
    let (zone, rest) = match zone_positions.as_slice() {
        [] => (None, words.clone()),
        [i] => {
            let mut rest = words.clone();
            let word = rest.remove(*i);
            (ctx.zones.parse(word), rest)
        }
        _ => return Err(DateExprError::UnrecognizedDate(input.to_string())),
    };

    let (local, explicit_time) = match resolve(&rest.join(" "), reference, &ctx.aliases) {
        Ok(ok) => ok,
        Err(e) => return Err(unknown_zone_or(e, &words, reference, ctx)),
    };

    if let Some(zone) = &zone {
        if !explicit_time {
            return Err(DateExprError::ZoneWithoutTime(zone.label().to_string()));
        }
        zone.to_utc(local).map_err(DateExprError::NonexistentTime)?;
    }

    Ok(ParsedExpr {
        local,
        has_time: explicit_time || is_bare_now_input(&rest) || local.time() != NaiveTime::MIN,
        zone,
    })
}

/// If the last word looks like a zone and the expression parses without
/// it, the real problem is an unknown zone, not a bad date.
fn unknown_zone_or(
    error: DateExprError,
    words: &[&str],
    reference: NaiveDateTime,
    ctx: &ParseContext,
) -> DateExprError {
    if let [head @ .., last] = words
        && !head.is_empty()
        && looks_like_zone(last)
        && resolve(&head.join(" "), reference, &ctx.aliases).is_ok()
    {
        return DateExprError::UnknownZone((*last).to_string());
    }
    error
}

fn is_bare_now_input(words: &[&str]) -> bool {
    matches!(words, [w] if w.eq_ignore_ascii_case("now"))
}

/// Splits a trailing `in <zone>` conversion target off `words`.
///
/// Returns the remaining words and the target zone, or the words
/// unchanged and `None` when there is no `in <zone>` suffix. A suffix
/// whose zone is unknown is an error.
///
/// ```
/// use datekit_core::date_expr::split_conversion;
/// use datekit_core::zone::ZoneTable;
///
/// let words: Vec<String> = ["9pm", "PST", "in", "UTC"].map(String::from).to_vec();
/// let (rest, target) = split_conversion(&words, &ZoneTable::default()).unwrap();
/// assert_eq!(rest, &words[..2]);
/// assert_eq!(target.unwrap().label(), "UTC");
/// ```
pub fn split_conversion<'a>(
    words: &'a [String],
    zones: &ZoneTable,
) -> Result<(&'a [String], Option<Zone>), DateExprError> {
    if let [head @ .., connector, last] = words
        && !head.is_empty()
        && connector.eq_ignore_ascii_case("in")
    {
        return match zones.parse(last) {
            Some(zone) => Ok((head, Some(zone))),
            None => Err(DateExprError::UnknownZone(last.clone())),
        };
    }
    Ok((words, None))
}

/// Rejoins tokens' original text with spaces, for handing off to a
/// string-based sub-parser ([`absolute_date::parse`], [`time_of_day::parse`])
/// or for an error message — the exact inverse of [`token::lex`]'s
/// whitespace splitting.
fn join_raw(tokens: &[LexToken]) -> String {
    tokens
        .iter()
        .map(|t| t.raw.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether `tokens` is exactly the single word `"now"` — the one keyword
/// whose *time* (not just date) has special-cased resolution, so it needs
/// to be recognized here rather than folded into [`KeywordAliases`].
fn is_bare_now(tokens: &[LexToken]) -> bool {
    matches!(tokens, [t] if t.raw == "now")
}

/// Splits `tokens` into a date part and an optional time-of-day part.
///
/// If an `at`/`@` token is present, everything before it is the date and
/// everything after it is the time (even if either side is empty — e.g.
/// `"at 2pm"` alone means today at 2pm). Otherwise:
///
/// - A "simple base" (a single keyword/weekday token, or a `next`/`prev`
///   modifier plus a weekday — two tokens) immediately followed by a bare
///   time needs no connector at all: `"yd 1600"`, `"wed 1500"`,
///   `"last tue 1500"`. Restricted to these shapes (rather than any date)
///   because a bare 3-4 digit trailing token is genuinely ambiguous with
///   a two-part absolute date like `"April 2028"` — a keyword or weekday
///   name is unambiguous, so there's no such collision to worry about.
/// - If the whole remaining token sequence looks like a bare time
///   (contains `:` or ends in `am`/`pm`) and parses as one, it's
///   time-only with no date given (defaults to the reference date). A
///   plain digit string with neither of those markers (e.g. `"1400"`) is
///   normally *not* treated as a bare time, since that would collide with
///   bare-year parsing (`"1400"` as a year) — but `had_offsets` relaxes
///   this when the expression already had an offset chunk elsewhere
///   (e.g. `"+2d 0600"`): a bare year is never realistically combined
///   with a day/week/month/year offset, so a lone leftover 3-4 digit
///   token in that situation is far more likely a clock time.
fn split_base_and_time(
    tokens: &[LexToken],
    aliases: &KeywordAliases,
    had_offsets: bool,
) -> (Vec<LexToken>, Vec<LexToken>) {
    if let Some(pos) = tokens.iter().position(|t| t.kind == TokenKind::At) {
        return (tokens[..pos].to_vec(), tokens[pos + 1..].to_vec());
    }

    if tokens.len() >= 2 {
        let (base_part, time_part) = tokens.split_at(tokens.len() - 1);
        let is_simple_base = match base_part {
            [t] => aliases.get(&t.raw).is_some() || matches!(t.kind, TokenKind::Weekday(_)),
            [modifier, t] => {
                matches!(modifier.kind, TokenKind::Next | TokenKind::Prev)
                    && matches!(t.kind, TokenKind::Weekday(_))
            }
            _ => false,
        };
        if is_simple_base && time_of_day::parse(&time_part[0].raw).is_some() {
            return (base_part.to_vec(), vec![time_part[0].clone()]);
        }

        // A trailing token with an unambiguous time marker (`:`, `am`/
        // `pm`, or military-time notation like "2023hrs") splits off as
        // the time regardless of what the base looks like — unlike the
        // `is_simple_base` case above, this doesn't need to be
        // restricted to a keyword/weekday base, since the marker itself
        // (not the base's shape) is what rules out a collision with an
        // absolute date like "April 2028": no valid date format ever
        // ends in a colon, am/pm, or an hrs/hr/h suffix.
        if !base_part.is_empty()
            && time_of_day::looks_like_time(&time_part[0].raw)
            && time_of_day::parse(&time_part[0].raw).is_some()
        {
            return (base_part.to_vec(), vec![time_part[0].clone()]);
        }
    }

    if !tokens.is_empty() {
        let joined = join_raw(tokens);
        let plausible_time = time_of_day::looks_like_time(&joined)
            || (had_offsets && time_of_day::is_bare_digit_time(&joined));
        if plausible_time && time_of_day::parse(&joined).is_some() {
            return (Vec::new(), tokens.to_vec());
        }
    }

    (tokens.to_vec(), Vec::new())
}

/// Parses the base-date portion of an expression: either a relative
/// keyword (resolved through `aliases`) or an absolute date, defaulting to
/// `reference`'s year when the absolute date omits one, and defaulting to
/// `reference` itself when the base is empty (i.e. the whole expression
/// was just offsets, or just a time of day).
fn parse_base_date(
    base: &str,
    reference: NaiveDate,
    aliases: &KeywordAliases,
) -> Result<NaiveDate, DateExprError> {
    let trimmed = base.trim();

    if trimmed.is_empty() {
        return Ok(reference);
    }

    if let Some(keyword) = aliases.get(trimmed) {
        return Ok(keyword.resolve(reference));
    }

    absolute_date::parse(trimmed, reference.year())
        .ok_or_else(|| DateExprError::UnrecognizedDate(base.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed reference date-time (at midnight) used throughout these
    /// tests so results are deterministic regardless of when the test
    /// suite runs. Midnight means "now" behaves just like "today" here;
    /// see `reference_with_time` for tests of "now"'s time-carrying
    /// behavior specifically.
    fn reference() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 7, 8)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap()
    }

    /// A reference with a distinct, non-midnight time of day, for testing
    /// that bare "now" carries it through while "today" still doesn't.
    fn reference_with_time() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 7, 8)
            .unwrap()
            .and_hms_opt(9, 15, 0)
            .unwrap()
    }

    /// Expected result helper: a date at midnight, since `parse_date_expr`
    /// returns a `NaiveDateTime`.
    fn d(y: i32, m: u32, day: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, day)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap()
    }

    /// Expected result helper for a date plus a time of day.
    fn dt(y: i32, m: u32, day: u32, hour: u32, minute: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, day)
            .unwrap()
            .and_hms_opt(hour, minute, 0)
            .unwrap()
    }

    #[test]
    fn keyword_today() {
        assert_eq!(
            parse_date_expr("today", reference()).unwrap(),
            d(2026, 7, 8)
        );
        assert_eq!(
            parse_date_expr("Today", reference()).unwrap(),
            d(2026, 7, 8)
        );
        assert_eq!(parse_date_expr("now", reference()).unwrap(), d(2026, 7, 8));
    }

    #[test]
    fn bare_now_carries_references_actual_time_of_day() {
        // Unlike "today" (and every other keyword), bare "now" with no
        // explicit time attached picks up the reference's actual time of
        // day rather than defaulting to midnight.
        assert_eq!(
            parse_date_expr("now", reference_with_time()).unwrap(),
            reference_with_time()
        );
        assert_eq!(
            parse_date_expr("today", reference_with_time()).unwrap(),
            d(2026, 7, 8)
        );
    }

    #[test]
    fn now_with_explicit_time_uses_the_given_time_not_the_actual_one() {
        assert_eq!(
            parse_date_expr("now at 3pm", reference_with_time()).unwrap(),
            dt(2026, 7, 8, 15, 0)
        );
    }

    #[test]
    fn now_combines_with_offsets_using_its_actual_time() {
        assert_eq!(
            parse_date_expr("now plus 2 days", reference_with_time()).unwrap(),
            dt(2026, 7, 10, 9, 15)
        );
    }

    #[test]
    fn keyword_yesterday_and_tomorrow() {
        assert_eq!(
            parse_date_expr("yesterday", reference()).unwrap(),
            d(2026, 7, 7)
        );
        assert_eq!(
            parse_date_expr("tomorrow", reference()).unwrap(),
            d(2026, 7, 9)
        );
    }

    // --- Day-of-week keywords ---
    // reference() = 2026-07-08, a Wednesday.

    #[test]
    fn bare_weekday_means_next_occurrence_even_when_today_matches() {
        // Today is Wednesday; bare "wed" still means the *next* one, not
        // today (7 days out), per spec.
        assert_eq!(parse_date_expr("wed", reference()).unwrap(), d(2026, 7, 15));
        assert_eq!(
            parse_date_expr("wednesday", reference()).unwrap(),
            d(2026, 7, 15)
        );
    }

    #[test]
    fn bare_weekday_nearest_future_occurrence_for_other_days() {
        assert_eq!(parse_date_expr("fri", reference()).unwrap(), d(2026, 7, 10));
        assert_eq!(parse_date_expr("mon", reference()).unwrap(), d(2026, 7, 13));
        assert_eq!(parse_date_expr("sun", reference()).unwrap(), d(2026, 7, 12));
    }

    #[test]
    fn next_weekday_explicit_modifier() {
        assert_eq!(
            parse_date_expr("next wed", reference()).unwrap(),
            d(2026, 7, 15)
        );
        assert_eq!(
            parse_date_expr("next fri", reference()).unwrap(),
            d(2026, 7, 10)
        );
    }

    #[test]
    fn prev_previous_last_are_equivalent_modifiers() {
        assert_eq!(
            parse_date_expr("prev wed", reference()).unwrap(),
            d(2026, 7, 1)
        );
        assert_eq!(
            parse_date_expr("previous wed", reference()).unwrap(),
            d(2026, 7, 1)
        );
        assert_eq!(
            parse_date_expr("last wed", reference()).unwrap(),
            d(2026, 7, 1)
        );
        assert_eq!(
            parse_date_expr("last fri", reference()).unwrap(),
            d(2026, 7, 3)
        );
    }

    #[test]
    fn weekday_single_letter_and_alternate_abbreviations() {
        assert_eq!(parse_date_expr("m", reference()).unwrap(), d(2026, 7, 13)); // Monday
        assert_eq!(parse_date_expr("t", reference()).unwrap(), d(2026, 7, 14)); // Tuesday
        assert_eq!(parse_date_expr("w", reference()).unwrap(), d(2026, 7, 15)); // Wednesday
        assert_eq!(parse_date_expr("r", reference()).unwrap(), d(2026, 7, 9)); // Thursday
        assert_eq!(parse_date_expr("f", reference()).unwrap(), d(2026, 7, 10)); // Friday
        assert_eq!(parse_date_expr("sa", reference()).unwrap(), d(2026, 7, 11)); // Saturday
        assert_eq!(parse_date_expr("su", reference()).unwrap(), d(2026, 7, 12)); // Sunday
        assert_eq!(
            parse_date_expr("tues", reference()).unwrap(),
            d(2026, 7, 14)
        );
        assert_eq!(parse_date_expr("thu", reference()).unwrap(), d(2026, 7, 9));
        assert_eq!(
            parse_date_expr("thurs", reference()).unwrap(),
            d(2026, 7, 9)
        );
    }

    #[test]
    fn weekday_combines_with_explicit_time_via_at_connector() {
        assert_eq!(
            parse_date_expr("wed at 3pm", reference()).unwrap(),
            dt(2026, 7, 15, 15, 0)
        );
        assert_eq!(
            parse_date_expr("next fri @ 1400", reference()).unwrap(),
            dt(2026, 7, 10, 14, 0)
        );
    }

    #[test]
    fn weekday_combines_with_implicit_bare_time_no_connector() {
        // Same convenience as "yd 1600"/"td 2300": a single weekday token
        // followed directly by a bare time, no "at"/"@" needed.
        assert_eq!(
            parse_date_expr("wed 1500", reference()).unwrap(),
            dt(2026, 7, 15, 15, 0)
        );
    }

    #[test]
    fn weekday_combines_with_offsets() {
        assert_eq!(
            parse_date_expr("next wed plus 1 week", reference()).unwrap(),
            d(2026, 7, 22)
        );
        assert_eq!(
            parse_date_expr("wed @ 2pm + 2 hours", reference()).unwrap(),
            dt(2026, 7, 15, 16, 0)
        );
    }

    #[test]
    fn modifier_plus_weekday_plus_bare_time_needs_no_connector() {
        // "last tue 1500": the shape choose_split relies on to correctly
        // split "today last tue 1500" into ("today", "last tue 1500").
        assert_eq!(
            parse_date_expr("last tue 1500", reference()).unwrap(),
            dt(2026, 7, 7, 15, 0)
        );
    }

    #[test]
    fn military_time_attaches_to_an_absolute_date_with_no_connector() {
        // "12/17 2023hrs": the exact reported bug. "2023hrs" is
        // unambiguously a time (the hrs marker rules out any date
        // reading), so it splits off even though "12/17" isn't a simple
        // keyword/weekday base — unlike bare "1500" after an absolute
        // date, which stays ambiguous and needs "at"/"@".
        assert_eq!(
            parse_date_expr("12/17 2023hrs", reference()).unwrap(),
            dt(2026, 12, 17, 20, 23)
        );
        assert_eq!(
            parse_date_expr("12/17 800hrs", reference()).unwrap(),
            dt(2026, 12, 17, 8, 0)
        );
    }

    #[test]
    fn military_time_alone_implies_today() {
        assert_eq!(
            parse_date_expr("2023hrs", reference()).unwrap(),
            dt(2026, 7, 8, 20, 23)
        );
    }

    #[test]
    fn signed_or_short_hour_compact_offsets_are_unaffected_by_military_time() {
        // A leading sign is explicit intent to offset, regardless of
        // digit shape; and a short hour count never looks like a valid
        // clock time in the first place.
        assert_eq!(
            parse_date_expr("today +2023h", reference()).unwrap(),
            dt(2026, 9, 30, 7, 0)
        );
        assert_eq!(
            parse_date_expr("today +2h", reference()).unwrap(),
            dt(2026, 7, 8, 2, 0)
        );
        assert_eq!(
            parse_date_expr("today +24h", reference()).unwrap(),
            d(2026, 7, 9)
        );
    }

    #[test]
    fn builtin_short_aliases() {
        assert_eq!(parse_date_expr("td", reference()).unwrap(), d(2026, 7, 8));
        assert_eq!(parse_date_expr("yd", reference()).unwrap(), d(2026, 7, 7));
        assert_eq!(parse_date_expr("yest", reference()).unwrap(), d(2026, 7, 7));
        assert_eq!(parse_date_expr("tm", reference()).unwrap(), d(2026, 7, 9));
        assert_eq!(parse_date_expr("tmrw", reference()).unwrap(), d(2026, 7, 9));
    }

    #[test]
    fn short_aliases_combine_with_offsets() {
        assert_eq!(
            parse_date_expr("td +2w", reference()).unwrap(),
            d(2026, 7, 22)
        );
    }

    #[test]
    fn user_defined_alias_is_recognized() {
        let mut aliases = KeywordAliases::default();
        aliases.insert("2moro", RelativeDay::Tomorrow);
        assert_eq!(
            parse_date_expr_with_aliases("2moro", reference(), &aliases).unwrap(),
            d(2026, 7, 9)
        );
    }

    #[test]
    fn user_alias_can_override_a_builtin() {
        let mut aliases = KeywordAliases::default();
        // Repoint "tm" from tomorrow to today.
        aliases.insert("tm", RelativeDay::Today);
        assert_eq!(
            parse_date_expr_with_aliases("tm", reference(), &aliases).unwrap(),
            d(2026, 7, 8)
        );
    }

    #[test]
    fn empty_expression_defaults_to_reference() {
        assert_eq!(parse_date_expr("", reference()).unwrap(), d(2026, 7, 8));
        assert_eq!(parse_date_expr("   ", reference()).unwrap(), d(2026, 7, 8));
    }

    #[test]
    fn absolute_iso_date() {
        assert_eq!(
            parse_date_expr("2026-01-01", reference()).unwrap(),
            d(2026, 1, 1)
        );
    }

    #[test]
    fn absolute_date_missing_year_uses_reference_year() {
        assert_eq!(
            parse_date_expr("03/05", reference()).unwrap(),
            d(2026, 3, 5)
        );
        assert_eq!(
            parse_date_expr("March 5", reference()).unwrap(),
            d(2026, 3, 5)
        );
        assert_eq!(
            parse_date_expr("5 March", reference()).unwrap(),
            d(2026, 3, 5)
        );
    }

    #[test]
    fn absolute_date_with_explicit_year() {
        assert_eq!(
            parse_date_expr("March 5, 2020", reference()).unwrap(),
            d(2020, 3, 5)
        );
        assert_eq!(
            parse_date_expr("07/08/2020", reference()).unwrap(),
            d(2020, 7, 8)
        );
    }

    #[test]
    fn two_digit_year_is_windowed_not_taken_literally() {
        // 00-68 -> 2000-2068
        assert_eq!(
            parse_date_expr("4/1/28", reference()).unwrap(),
            d(2028, 4, 1)
        );
        assert_eq!(
            parse_date_expr("July 8, 05", reference()).unwrap(),
            d(2005, 7, 8)
        );
        // 69-99 -> 1969-1999
        assert_eq!(
            parse_date_expr("07/08/99", reference()).unwrap(),
            d(1999, 7, 8)
        );
    }

    #[test]
    fn bare_year_defaults_to_january_first() {
        assert_eq!(parse_date_expr("1998", reference()).unwrap(), d(1998, 1, 1));
        // Still windowed like any other short year.
        assert_eq!(parse_date_expr("28", reference()).unwrap(), d(2028, 1, 1));
        assert_eq!(parse_date_expr("99", reference()).unwrap(), d(1999, 1, 1));
    }

    #[test]
    fn year_and_month_defaults_day_to_first() {
        assert_eq!(
            parse_date_expr("2028-04", reference()).unwrap(),
            d(2028, 4, 1)
        );
        assert_eq!(
            parse_date_expr("04/2028", reference()).unwrap(),
            d(2028, 4, 1)
        );
        assert_eq!(
            parse_date_expr("04-2028", reference()).unwrap(),
            d(2028, 4, 1)
        );
        assert_eq!(
            parse_date_expr("April 2028", reference()).unwrap(),
            d(2028, 4, 1)
        );
        assert_eq!(
            parse_date_expr("Apr 2028", reference()).unwrap(),
            d(2028, 4, 1)
        );
    }

    #[test]
    fn bare_year_combines_with_offsets() {
        assert_eq!(
            parse_date_expr("1998 plus 1 month", reference()).unwrap(),
            d(1998, 2, 1)
        );
    }

    #[test]
    fn numeric_offset_with_symbol() {
        assert_eq!(
            parse_date_expr("today +2 weeks", reference()).unwrap(),
            d(2026, 7, 22)
        );
        assert_eq!(
            parse_date_expr("today -10 days", reference()).unwrap(),
            d(2026, 6, 28)
        );
    }

    #[test]
    fn compact_shorthand_offset() {
        assert_eq!(
            parse_date_expr("today +2w", reference()).unwrap(),
            d(2026, 7, 22)
        );
        assert_eq!(
            parse_date_expr("today -2d", reference()).unwrap(),
            d(2026, 7, 6)
        );
        assert_eq!(
            parse_date_expr("today 1m", reference()).unwrap(),
            d(2026, 8, 8)
        );
        assert_eq!(
            parse_date_expr("today 1y", reference()).unwrap(),
            d(2027, 7, 8)
        );
        assert_eq!(
            parse_date_expr("today 2w ago", reference()).unwrap(),
            d(2026, 6, 24)
        );
        assert_eq!(
            parse_date_expr("today minus 2w", reference()).unwrap(),
            d(2026, 6, 24)
        );
        assert_eq!(
            parse_date_expr("td -21y", reference()).unwrap(),
            d(2005, 7, 8)
        );
    }

    #[test]
    fn worded_offset_plus_minus() {
        assert_eq!(
            parse_date_expr("today plus two weeks", reference()).unwrap(),
            d(2026, 7, 22)
        );
        assert_eq!(
            parse_date_expr("today minus three months", reference()).unwrap(),
            d(2026, 4, 8)
        );
        assert_eq!(
            parse_date_expr("plus two days today", reference()).unwrap(),
            d(2026, 7, 10)
        );
    }

    #[test]
    fn abbreviated_unit_words() {
        assert_eq!(
            parse_date_expr("today -21 yrs", reference()).unwrap(),
            d(2005, 7, 8)
        );
        assert_eq!(
            parse_date_expr("today minus 21 yr", reference()).unwrap(),
            d(2005, 7, 8)
        );
        assert_eq!(
            parse_date_expr("today +2 wks", reference()).unwrap(),
            d(2026, 7, 22)
        );
        assert_eq!(
            parse_date_expr("today +2 wk", reference()).unwrap(),
            d(2026, 7, 22)
        );
        assert_eq!(
            parse_date_expr("today +1 mos", reference()).unwrap(),
            d(2026, 8, 8)
        );
        assert_eq!(
            parse_date_expr("today +1 mo", reference()).unwrap(),
            d(2026, 8, 8)
        );
    }

    #[test]
    fn compact_shorthand_with_multi_letter_unit() {
        assert_eq!(
            parse_date_expr("td -21yrs", reference()).unwrap(),
            d(2005, 7, 8)
        );
        assert_eq!(
            parse_date_expr("td +2wks", reference()).unwrap(),
            d(2026, 7, 22)
        );
        assert_eq!(
            parse_date_expr("td +1mos", reference()).unwrap(),
            d(2026, 8, 8)
        );
    }

    #[test]
    fn standalone_plus_minus_symbol_as_separate_token() {
        // "-" / "+" as their own whitespace-separated token, distinct
        // from a sign embedded in the number itself or the compact
        // glued-token form.
        assert_eq!(
            parse_date_expr("td - 21 years", reference()).unwrap(),
            d(2005, 7, 8)
        );
        assert_eq!(
            parse_date_expr("td + 21 years", reference()).unwrap(),
            d(2047, 7, 8)
        );
    }

    #[test]
    fn offset_with_ago_suffix() {
        assert_eq!(
            parse_date_expr("2 weeks ago", reference()).unwrap(),
            d(2026, 6, 24)
        );
        assert_eq!(
            parse_date_expr("three months ago", reference()).unwrap(),
            d(2026, 4, 8)
        );
    }

    #[test]
    fn compound_number_words() {
        assert_eq!(
            parse_date_expr("today plus twenty one days", reference()).unwrap(),
            d(2026, 7, 29)
        );
        assert_eq!(
            parse_date_expr("today plus twenty-one days", reference()).unwrap(),
            d(2026, 7, 29)
        );
    }

    #[test]
    fn multiple_offsets_apply_in_order() {
        assert_eq!(
            parse_date_expr("today plus 1 month plus 10 days", reference()).unwrap(),
            d(2026, 8, 18)
        );
    }

    #[test]
    fn month_end_offset_clamps_like_calendar_arithmetic() {
        let jan_31 = d(2026, 1, 31);
        assert_eq!(
            parse_date_expr("2026-01-31 plus 1 month", jan_31).unwrap(),
            d(2026, 2, 28)
        );
    }

    #[test]
    fn unrecognized_date_is_an_error() {
        let err = parse_date_expr("not a date", reference()).unwrap_err();
        assert_eq!(
            err,
            DateExprError::UnrecognizedDate("not a date".to_string())
        );
    }

    // --- Time of day ---

    #[test]
    fn at_connector_with_24_hour_time() {
        assert_eq!(
            parse_date_expr("yesterday at 1200", reference()).unwrap(),
            dt(2026, 7, 7, 12, 0)
        );
        assert_eq!(
            parse_date_expr("today at 14:30", reference()).unwrap(),
            dt(2026, 7, 8, 14, 30)
        );
    }

    #[test]
    fn at_sign_connector_with_12_hour_time() {
        assert_eq!(
            parse_date_expr("td @ 1pm", reference()).unwrap(),
            dt(2026, 7, 8, 13, 0)
        );
        assert_eq!(
            parse_date_expr("td @ 1:30pm", reference()).unwrap(),
            dt(2026, 7, 8, 13, 30)
        );
        assert_eq!(
            parse_date_expr("td @ 1:30 PM", reference()).unwrap(),
            dt(2026, 7, 8, 13, 30)
        );
    }

    #[test]
    fn twelve_am_and_pm_are_midnight_and_noon() {
        assert_eq!(
            parse_date_expr("today at 12am", reference()).unwrap(),
            dt(2026, 7, 8, 0, 0)
        );
        assert_eq!(
            parse_date_expr("today at 12pm", reference()).unwrap(),
            dt(2026, 7, 8, 12, 0)
        );
    }

    #[test]
    fn time_offset_combines_with_at_connector() {
        // "td @ 1pm + 2 hours" -> today at 1pm, plus 2 hours -> 3pm.
        assert_eq!(
            parse_date_expr("td @ 1pm + 2 hours", reference()).unwrap(),
            dt(2026, 7, 8, 15, 0)
        );
        assert_eq!(
            parse_date_expr("td @ 1pm +2h", reference()).unwrap(),
            dt(2026, 7, 8, 15, 0)
        );
    }

    #[test]
    fn minute_offsets() {
        assert_eq!(
            parse_date_expr("today at 1pm plus 90 minutes", reference()).unwrap(),
            dt(2026, 7, 8, 14, 30)
        );
        assert_eq!(
            parse_date_expr("today at 1pm +30min", reference()).unwrap(),
            dt(2026, 7, 8, 13, 30)
        );
    }

    #[test]
    fn bare_time_with_no_date_implies_today() {
        assert_eq!(
            parse_date_expr("1pm", reference()).unwrap(),
            dt(2026, 7, 8, 13, 0)
        );
        assert_eq!(
            parse_date_expr("14:30", reference()).unwrap(),
            dt(2026, 7, 8, 14, 30)
        );
    }

    #[test]
    fn keyword_followed_by_bare_time_needs_no_connector() {
        // "yd 1600" / "td 2300": no "at"/"@", no colon, no am/pm — safe
        // because the leading token is a recognized keyword, unlike a
        // two-part absolute date such as "April 2028".
        assert_eq!(
            parse_date_expr("yd 1600", reference()).unwrap(),
            dt(2026, 7, 7, 16, 0)
        );
        assert_eq!(
            parse_date_expr("td 2300", reference()).unwrap(),
            dt(2026, 7, 8, 23, 0)
        );
    }

    #[test]
    fn year_month_absolute_date_unaffected_by_implicit_time_heuristic() {
        // "April 2028" must still mean April 1st, 2028 (year+month tier),
        // not "April" as a keyword (it isn't one) with "2028" as a time.
        assert_eq!(
            parse_date_expr("April 2028", reference()).unwrap(),
            d(2028, 4, 1)
        );
    }

    #[test]
    fn bare_digits_without_time_marker_stays_a_year_not_a_time() {
        // "1400" alone (no ':' or am/pm, no "at"/"@") stays bare-year
        // parsing, not a time — avoids colliding with the pre-existing
        // bare-year behavior.
        assert_eq!(parse_date_expr("1400", reference()).unwrap(), d(1400, 1, 1));
    }

    #[test]
    fn bare_digits_after_an_offset_are_a_time_not_a_year() {
        // "+2d 0600": once an offset is already present elsewhere in the
        // expression, a lone leftover bare 3-4 digit token is far more
        // plausibly a clock time than a bare year (nobody offsets a bare
        // year by days), so it's read as 06:00 with the date defaulting
        // to today, then the +2 day offset applied.
        assert_eq!(
            parse_date_expr("+2d 0600", reference()).unwrap(),
            dt(2026, 7, 10, 6, 0)
        );
        assert_eq!(
            parse_date_expr("0600 +2d", reference()).unwrap(),
            dt(2026, 7, 10, 6, 0)
        );
    }

    #[test]
    fn bare_year_with_offset_still_a_year_when_not_a_valid_time() {
        // "9999" has the ambiguous 4-digit shape, but doesn't parse as a
        // valid 24-hour time (hour 99, minute 99 are both out of range),
        // so the had_offsets relaxation correctly leaves it as a bare
        // year rather than forcing a time interpretation onto it.
        assert_eq!(
            parse_date_expr("9999 plus 1 month", reference()).unwrap(),
            d(9999, 2, 1)
        );
    }

    #[test]
    fn unrecognized_time_is_an_error() {
        let err = parse_date_expr("today at 25:99", reference()).unwrap_err();
        assert_eq!(err, DateExprError::UnrecognizedTime("25:99".to_string()));
    }

    // --- ISO-8601-style "T" date/time separator ---

    #[test]
    fn iso_t_separator_glues_slash_date_to_bare_4_digit_time() {
        // The other exact reported example: "12/10T1234".
        assert_eq!(
            parse_date_expr("12/10T1234", reference()).unwrap(),
            dt(2026, 12, 10, 12, 34)
        );
    }

    #[test]
    fn iso_t_separator_glues_full_iso_date_to_time_with_seconds() {
        assert_eq!(
            parse_date_expr("2025-12-01T12:23:23", reference()).unwrap(),
            NaiveDate::from_ymd_opt(2025, 12, 1)
                .unwrap()
                .and_hms_opt(12, 23, 23)
                .unwrap()
        );
    }

    #[test]
    fn iso_t_separator_is_case_insensitive() {
        assert_eq!(
            parse_date_expr("2025-12-01t12:23:23", reference()).unwrap(),
            parse_date_expr("2025-12-01T12:23:23", reference()).unwrap()
        );
    }

    #[test]
    fn iso_t_separator_works_with_dash_date_and_colon_time_no_seconds() {
        assert_eq!(
            parse_date_expr("12-10T12:34", reference()).unwrap(),
            dt(2026, 12, 10, 12, 34)
        );
    }

    #[test]
    fn iso_t_separator_works_with_12_hour_and_military_time() {
        assert_eq!(
            parse_date_expr("12/10T2pm", reference()).unwrap(),
            dt(2026, 12, 10, 14, 0)
        );
        assert_eq!(
            parse_date_expr("12/17T2023hrs", reference()).unwrap(),
            dt(2026, 12, 17, 20, 23)
        );
    }

    #[test]
    fn iso_t_separator_works_with_full_year_explicit_date() {
        assert_eq!(
            parse_date_expr("07/08/2020T0900", reference()).unwrap(),
            dt(2020, 7, 8, 9, 0)
        );
    }

    #[test]
    fn iso_t_separator_works_with_year_month_and_bare_year_dates() {
        // Day (and month, for the bare-year case) default the same way
        // they would without a "T" time attached.
        assert_eq!(
            parse_date_expr("2028-04T1200", reference()).unwrap(),
            dt(2028, 4, 1, 12, 0)
        );
        assert_eq!(
            parse_date_expr("2028T1200", reference()).unwrap(),
            dt(2028, 1, 1, 12, 0)
        );
    }

    #[test]
    fn iso_t_separator_combines_with_a_trailing_offset() {
        assert_eq!(
            parse_date_expr("2025-12-01T12:00 +2 days", reference()).unwrap(),
            NaiveDate::from_ymd_opt(2025, 12, 3)
                .unwrap()
                .and_hms_opt(12, 0, 0)
                .unwrap()
        );
        assert_eq!(
            parse_date_expr("2025-12-01T12:00 +2d", reference()).unwrap(),
            NaiveDate::from_ymd_opt(2025, 12, 3)
                .unwrap()
                .and_hms_opt(12, 0, 0)
                .unwrap()
        );
    }

    #[test]
    fn iso_t_separator_invalid_time_is_still_an_error() {
        let err = parse_date_expr("12/10T99", reference()).unwrap_err();
        assert_eq!(err, DateExprError::UnrecognizedTime("99".to_string()));
    }

    #[test]
    fn t_containing_words_without_iso_shape_are_unaffected() {
        // Regression guard: weekday abbreviations and the "at" connector
        // itself both contain a 't' but must keep behaving exactly as
        // before — no accidental splitting.
        assert_eq!(parse_date_expr("sat", reference()).unwrap(), d(2026, 7, 11));
        assert_eq!(
            parse_date_expr("today at 1200", reference()).unwrap(),
            dt(2026, 7, 8, 12, 0)
        );
    }
}
