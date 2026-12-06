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
mod time_split;
mod token;
mod weekday;

pub use aliases::{KeywordAliases, RelativeDay};
pub use split::choose_split;

use crate::zone::{NonexistentLocalTime, Zone, ZoneTable, looks_like_zone};
use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use chrono_tz::Tz;
use offset::TimeUnit;
use std::fmt;
use token::{LexToken, lex};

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
    resolve(input, reference, aliases, false).map(|(dt, _)| dt)
}

/// Parses `input` with no zone support. Returns the date-time and
/// whether the expression carried an explicit time of day.
fn resolve(
    input: &str,
    reference: NaiveDateTime,
    aliases: &KeywordAliases,
    bare_times: bool,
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

    let rules = time_split::Rules {
        aliases,
        had_offsets: !offsets.is_empty(),
        bare_times: bare_times.then_some(reference.year()),
    };
    let (date_tokens, time_tokens) = time_split::split(&base_tokens, &rules);

    let date = if let Some(d) = weekday::resolve_base(&date_tokens, reference.date()) {
        d
    } else {
        let date_str = join_raw(&date_tokens);
        parse_base_date(&date_str, reference.date(), aliases)?
    };

    let from_now =
        is_bare_now(&date_tokens) || (date_tokens.is_empty() && has_clock_offset(&offsets));
    let time = time_of(&time_tokens, from_now, reference)?;

    let mut dt = date.and_time(time);

    for (value, unit) in offsets {
        dt = offset::apply(dt, value, unit)?;
    }

    Ok((dt, !time_tokens.is_empty()))
}

/// The time of day: the explicit time, else now's time when `from_now`
/// (bare `now`, or `+2h` / `in 90 minutes` with no date), else midnight.
fn time_of(
    time_tokens: &[LexToken],
    from_now: bool,
    reference: NaiveDateTime,
) -> Result<NaiveTime, DateExprError> {
    if !time_tokens.is_empty() {
        let text = join_raw(time_tokens);
        return time_of_day::parse(&text).ok_or(DateExprError::UnrecognizedTime(text));
    }
    Ok(if from_now {
        reference.time()
    } else {
        NaiveTime::MIN
    })
}

fn has_clock_offset(offsets: &[(i64, TimeUnit)]) -> bool {
    offsets
        .iter()
        .any(|(_, unit)| matches!(unit, TimeUnit::Hour | TimeUnit::Minute))
}

/// The lookup tables a zone-aware parse needs: keyword aliases and zone
/// abbreviations. Both start with the built-ins.
#[derive(Clone, Debug, Default)]
pub struct ParseContext {
    pub aliases: KeywordAliases,
    pub zones: ZoneTable,
    /// Read a bare 3-4 digit number (`0900`, `2100`) as a 24-hour time
    /// unless it reads as a nearby year. Off for dcalc, where `1998` alone
    /// is a year; on for quick add.
    pub bare_times: bool,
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

    let (local, explicit_time) =
        match resolve(&rest.join(" "), reference, &ctx.aliases, ctx.bare_times) {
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
        && resolve(&head.join(" "), reference, &ctx.aliases, ctx.bare_times).is_ok()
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
mod tests;
