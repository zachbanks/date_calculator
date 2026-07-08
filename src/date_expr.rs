//! Parsing of human-readable date (and optionally time) expressions.
//!
//! This module turns a free-form string like `"today"`, `"2026-01-01"`,
//! `"today plus 2 weeks"`, `"yesterday at 1200"`, or `"td @ 1pm + 2 hours"`
//! into a concrete [`chrono::NaiveDateTime`].
//!
//! An expression is made of up to three independent pieces, which may be
//! interleaved in any order:
//!
//! 1. Zero or more **offset chunks**, e.g. `"plus 2 weeks"`, `"-3 months"`,
//!    `"two days ago"`, `"+2 hours"`, or compact shorthand like
//!    `"+2w"`/`"-3d"`/`"1m"`/`"1y"`/`"+2h"`. Each chunk is
//!    `[operator]? number unit [ago]?`, or a single glued token
//!    `[+-]?number[dwmyh]`.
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
//!    occurrence. See `resolve_weekday_base`'s doc comment for the full
//!    abbreviation table.
//! 3. An optional **time of day**, introduced by `at` or `@`
//!    (`"yesterday at 1200"`, `"td @ 1pm"`), in 24-hour (`14:30`, `1430`)
//!    or 12-hour (`2pm`, `2:30pm`, `2:30 PM`) form. If omitted, the time
//!    defaults to midnight. A time with no date at all (`"1pm"` alone,
//!    recognized by its `am`/`pm` suffix or `:` separator) implies today's
//!    date. A single keyword immediately followed by a bare time needs no
//!    connector at all (`"yd 1600"`, `"td 2300"`) — safe because a
//!    keyword is one unambiguous token, unlike a two-part absolute date
//!    such as `"April 2028"`.
//!
//! Relative keywords resolve through [`KeywordAliases`], which comes
//! pre-populated with built-ins (`today`/`now`/`td`,
//! `yesterday`/`yest`/`yd`, `tomorrow`/`tmrw`/`tm`) and can be extended
//! with user-defined aliases loaded from a config file (see
//! [`crate::config`]).
//!
//! Offsets are applied to the base date/time in the order they appear.

use chrono::{Datelike, Months, NaiveDate, NaiveDateTime, NaiveTime};
use std::collections::HashMap;
use std::fmt;

/// One of the three relative-day concepts that keyword aliases resolve to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelativeDay {
    Today,
    Yesterday,
    Tomorrow,
}

impl RelativeDay {
    /// Parses a canonical keyword name, as written on the right-hand side
    /// of an alias in a config file (e.g. `2moro = "tomorrow"`).
    /// Case-insensitive.
    pub fn from_canonical_name(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "today" => Some(Self::Today),
            "yesterday" => Some(Self::Yesterday),
            "tomorrow" => Some(Self::Tomorrow),
            _ => None,
        }
    }

    fn resolve(self, reference: NaiveDate) -> NaiveDate {
        match self {
            Self::Today => reference,
            Self::Yesterday => reference - chrono::Duration::days(1),
            Self::Tomorrow => reference + chrono::Duration::days(1),
        }
    }
}

/// Maps alias words (e.g. `"today"`, `"td"`, `"tmrw"`) to the
/// [`RelativeDay`] they stand for.
///
/// Pre-populated with sensible built-in aliases via [`Default`]; extend it
/// with [`KeywordAliases::insert`] to add or override aliases (this is how
/// user config file entries are layered on top — see [`crate::config`]).
#[derive(Debug, Clone)]
pub struct KeywordAliases(HashMap<String, RelativeDay>);

impl Default for KeywordAliases {
    fn default() -> Self {
        let mut map = HashMap::new();
        for word in ["today", "now", "td"] {
            map.insert(word.to_string(), RelativeDay::Today);
        }
        for word in ["yesterday", "yest", "yd"] {
            map.insert(word.to_string(), RelativeDay::Yesterday);
        }
        for word in ["tomorrow", "tmrw", "tm"] {
            map.insert(word.to_string(), RelativeDay::Tomorrow);
        }
        Self(map)
    }
}

impl KeywordAliases {
    /// Adds a new alias, or repoints an existing one, to `keyword`.
    pub fn insert(&mut self, alias: impl Into<String>, keyword: RelativeDay) {
        self.0.insert(alias.into(), keyword);
    }

    fn get(&self, word: &str) -> Option<RelativeDay> {
        self.0.get(word).copied()
    }
}

/// A calendar or clock unit that an offset can be expressed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TimeUnit {
    Minute,
    Hour,
    Day,
    Week,
    Month,
    Year,
}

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
/// use date_calculator::date_expr::parse_date_expr;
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

/// Like [`parse_date_expr`], but resolves relative keywords through a
/// caller-supplied [`KeywordAliases`] table instead of just the built-ins.
pub fn parse_date_expr_with_aliases(
    input: &str,
    reference: NaiveDateTime,
    aliases: &KeywordAliases,
) -> Result<NaiveDateTime, DateExprError> {
    let tokens: Vec<String> = input
        .to_lowercase()
        .replace(',', " ")
        .split_whitespace()
        .map(String::from)
        .collect();

    let mut offsets: Vec<(i64, TimeUnit)> = Vec::new();
    let mut base_tokens: Vec<String> = Vec::new();

    let mut i = 0;
    while i < tokens.len() {
        if let Some((value, unit, consumed)) = try_consume_offset(&tokens[i..]) {
            offsets.push((value, unit));
            i += consumed;
        } else {
            base_tokens.push(tokens[i].clone());
            i += 1;
        }
    }

    let (date_tokens, time_tokens) =
        split_time_tokens(&base_tokens, aliases, !offsets.is_empty());

    let date = if let Some(d) = resolve_weekday_base(&date_tokens, reference.date()) {
        d
    } else {
        let date_str = date_tokens.join(" ");
        parse_base_date(&date_str, reference.date(), aliases)?
    };

    let time = if !time_tokens.is_empty() {
        let time_str = time_tokens.join(" ");
        parse_time_of_day(&time_str)
            .ok_or_else(|| DateExprError::UnrecognizedTime(time_str.clone()))?
    } else if date_tokens.len() == 1 && date_tokens[0] == "now" {
        // Bare "now" with no explicit time: carry the actual current time
        // of day from `reference`, rather than defaulting to midnight
        // like every other keyword/date.
        reference.time()
    } else {
        NaiveTime::MIN
    };

    let mut dt = date.and_time(time);

    for (value, unit) in offsets {
        dt = apply_offset(dt, value, unit)?;
    }

    Ok(dt)
}

/// Splits a list of unquoted CLI word tokens into a `(START, END)` pair of
/// expression strings, when the caller can't just treat the raw argv as
/// two pre-quoted strings (e.g. `dcalc today last tue 1500`, where the
/// user typed 4 separate shell words instead of quoting `"last tue
/// 1500"`).
///
/// Tries every possible split point, closest to the middle first, and
/// picks the first one where *both* halves actually parse as valid
/// expressions via [`parse_date_expr_with_aliases`] — rather than blindly
/// bisecting the token count, which breaks as soon as one side needs a
/// different number of words than the other (`"today"` is 1 word,
/// `"last tue 1500"` is 3). Falls back to an even split if no split
/// point validates on both sides, so a genuinely invalid expression still
/// gets a sensible (if arbitrary) `(START, END)` string pair to fail on
/// with a clear per-side error message.
///
/// A single token is always `("today", token)`, matching the CLI's
/// existing single-argument convenience.
pub fn choose_split(
    tokens: &[String],
    reference: NaiveDateTime,
    aliases: &KeywordAliases,
) -> (String, String) {
    if let [only] = tokens {
        return ("today".to_string(), only.clone());
    }

    let n = tokens.len();
    let mid = n / 2;
    let mut split_points: Vec<usize> = (1..n).collect();
    split_points.sort_by_key(|&i| (i as i64 - mid as i64).abs());

    for split in split_points {
        let start = tokens[..split].join(" ");
        let end = tokens[split..].join(" ");
        if parse_date_expr_with_aliases(&start, reference, aliases).is_ok()
            && parse_date_expr_with_aliases(&end, reference, aliases).is_ok()
        {
            return (start, end);
        }
    }

    (tokens[..mid].join(" "), tokens[mid..].join(" "))
}

/// Splits `tokens` into a date part and an optional time-of-day part.
///
/// If an `at` or `@` token is present, everything before it is the date
/// and everything after it is the time (even if either side is empty —
/// e.g. `"at 2pm"` alone means today at 2pm). Otherwise, if the whole
/// token sequence looks like a bare time (contains `:` or ends in
/// `am`/`pm`) and parses as one, it's treated as time-only with no date
/// given (defaults to the reference date).
///
/// A plain digit string with neither of those markers (e.g. `"1400"`) is
/// normally *not* treated as a bare time, since that would collide with
/// bare-year parsing (`"1400"` as a year) in [`parse_base_date`] — but
/// `had_offsets` relaxes this when the expression already had an offset
/// chunk elsewhere (e.g. `"+2d 1400"`): a bare year is never realistically
/// combined with a day/week/month/year offset, so a lone leftover 3-4
/// digit token in that situation is far more likely a clock time.
fn split_time_tokens(
    tokens: &[String],
    aliases: &KeywordAliases,
    had_offsets: bool,
) -> (Vec<String>, Vec<String>) {
    if let Some(pos) = tokens.iter().position(|t| t == "at" || t == "@") {
        return (tokens[..pos].to_vec(), tokens[pos + 1..].to_vec());
    }

    // Implicit trailing time with no connector at all, e.g. "yd 1600",
    // "td 2300", "wed 1500", or "last tue 1500": the last token is a bare
    // time (no colon or am/pm needed, unlike the whole-input fallback
    // below), and everything before it is a "simple base" — a single
    // recognized keyword/weekday word, or a next/prev modifier plus a
    // weekday (2 tokens). Restricted to these shapes (rather than any
    // date) because a bare 3-4 digit trailing token is genuinely
    // ambiguous with a two-part absolute date like "April 2028" — a
    // keyword or weekday name is unambiguous, so there's no such
    // collision to worry about here.
    if tokens.len() >= 2 {
        let (base_part, time_part) = tokens.split_at(tokens.len() - 1);
        let is_simple_base = match base_part {
            [w] => aliases.get(w).is_some() || parse_weekday_word(w).is_some(),
            [modifier, w] => {
                matches!(modifier.as_str(), "next" | "prev" | "previous" | "last")
                    && parse_weekday_word(w).is_some()
            }
            _ => false,
        };
        if is_simple_base && parse_time_of_day(&time_part[0]).is_some() {
            return (base_part.to_vec(), vec![time_part[0].clone()]);
        }
    }

    if !tokens.is_empty() {
        let joined = tokens.join(" ");
        let plausible_time = looks_like_time(&joined) || (had_offsets && is_bare_digit_time(&joined));
        if plausible_time && parse_time_of_day(&joined).is_some() {
            return (Vec::new(), tokens.to_vec());
        }
    }

    (tokens.to_vec(), Vec::new())
}

/// Whether `s` has a marker that suggests it's a time of day rather than a
/// date: a `:` separator, or an `am`/`pm` suffix.
fn looks_like_time(s: &str) -> bool {
    s.contains(':') || s.ends_with("am") || s.ends_with("pm")
}

/// Whether `s` is a plain 3-4 digit string with no separators or suffix at
/// all, e.g. `"0600"` or `"930"` — the shape `parse_24_hour_time` accepts
/// for bare-digit times, but ambiguous with a bare year on its own (see
/// [`split_time_tokens`]'s `had_offsets` gating).
fn is_bare_digit_time(s: &str) -> bool {
    (s.len() == 3 || s.len() == 4) && s.chars().all(|c| c.is_ascii_digit())
}

/// Parses a time of day in 24-hour (`"14:30"`, `"14:30:00"`, `"1430"`) or
/// 12-hour (`"2pm"`, `"2:30pm"`, `"2:30 pm"`) form. Whitespace anywhere in
/// `s` is ignored, so `"2 pm"` and `"2pm"` are equivalent.
fn parse_time_of_day(s: &str) -> Option<NaiveTime> {
    let compact: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.is_empty() {
        return None;
    }
    parse_12_hour_time(&compact).or_else(|| parse_24_hour_time(&compact))
}

/// Parses a 12-hour time like `"2pm"`, `"2:30pm"`, `"12am"` (midnight), or
/// `"12pm"` (noon). `s` must have no whitespace and already be lowercase.
fn parse_12_hour_time(s: &str) -> Option<NaiveTime> {
    let (digits, is_pm) = if let Some(rest) = s.strip_suffix("am") {
        (rest, false)
    } else if let Some(rest) = s.strip_suffix("pm") {
        (rest, true)
    } else {
        return None;
    };

    let (hour_str, minute_str) = match digits.split_once(':') {
        Some((h, m)) => (h, m),
        None => (digits, "0"),
    };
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
fn parse_24_hour_time(s: &str) -> Option<NaiveTime> {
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

/// Attempts to consume a single offset chunk (`[operator]? number unit [ago]?`)
/// from the start of `tokens`. Returns the signed offset value, its unit,
/// and how many tokens were consumed. Returns `None` without side effects
/// if `tokens` doesn't start with a valid offset chunk, so the caller can
/// fall back to treating `tokens[0]` as part of the base date.
fn try_consume_offset(tokens: &[String]) -> Option<(i64, TimeUnit, usize)> {
    let mut idx = 0;
    let mut sign: i64 = 1;

    match tokens.first().map(String::as_str) {
        Some("plus") | Some("+") => {
            sign = 1;
            idx += 1;
        }
        Some("minus") | Some("-") => {
            sign = -1;
            idx += 1;
        }
        _ => {}
    }

    // Compact shorthand, e.g. "+2w", "-3d", "1m", "1y", "+2h": a single
    // token with no space between the (optionally signed) number and a
    // unit suffix. Tried before the spaced-out forms since a bare "2w"
    // would otherwise fail `parse_number_phrase` (it isn't a plain
    // integer) and fall through anyway, but checking it first avoids that
    // wasted work.
    if let Some((value, unit)) = tokens.get(idx).and_then(|t| parse_compact_offset(t)) {
        idx += 1;
        let mut value = sign * value;
        if tokens.get(idx).map(String::as_str) == Some("ago") {
            value = -value;
            idx += 1;
        }
        return Some((value, unit, idx));
    }

    let (number, consumed) = parse_number_phrase(&tokens[idx..])?;
    idx += consumed;

    let unit = parse_unit(tokens.get(idx)?)?;
    idx += 1;

    let mut value = sign * number;
    if tokens.get(idx).map(String::as_str) == Some("ago") {
        value = -value;
        idx += 1;
    }

    Some((value, unit, idx))
}

/// Parses a compact offset token like `"+2w"`, `"-3d"`, `"1m"`, `"1y"`,
/// `"+2h"`, or `"-21yrs"`: an optionally-signed integer immediately
/// followed by a unit suffix (single-letter `d`/`w`/`m`/`y`/`h`, or a
/// longer abbreviation like `yr`/`yrs`/`wk`/`wks`/`mo`/`mos`/`hr`/`hrs`/
/// `min`/`mins`, or the full word), with no space between them.
fn parse_compact_offset(token: &str) -> Option<(i64, TimeUnit)> {
    // Longest suffix first, so e.g. "yrs" is matched whole rather than
    // leaving "21yr" + a stray "s" (not that "y" vs "yr" vs "yrs" could
    // actually collide here, since none is a suffix of another, but this
    // keeps the intent explicit and future-proofs new aliases).
    const SUFFIXES: &[(&str, TimeUnit)] = &[
        ("minutes", TimeUnit::Minute),
        ("minute", TimeUnit::Minute),
        ("years", TimeUnit::Year),
        ("months", TimeUnit::Month),
        ("weeks", TimeUnit::Week),
        ("hours", TimeUnit::Hour),
        ("days", TimeUnit::Day),
        ("year", TimeUnit::Year),
        ("month", TimeUnit::Month),
        ("week", TimeUnit::Week),
        ("hour", TimeUnit::Hour),
        ("day", TimeUnit::Day),
        ("mins", TimeUnit::Minute),
        ("min", TimeUnit::Minute),
        ("yrs", TimeUnit::Year),
        ("mos", TimeUnit::Month),
        ("wks", TimeUnit::Week),
        ("hrs", TimeUnit::Hour),
        ("yr", TimeUnit::Year),
        ("mo", TimeUnit::Month),
        ("wk", TimeUnit::Week),
        ("hr", TimeUnit::Hour),
        ("y", TimeUnit::Year),
        ("m", TimeUnit::Month),
        ("w", TimeUnit::Week),
        ("d", TimeUnit::Day),
        ("h", TimeUnit::Hour),
    ];

    let mut matches = SUFFIXES
        .iter()
        .filter(|(suffix, _)| token.ends_with(suffix) && token.len() > suffix.len());
    let (suffix, unit) = matches.next()?;

    let digits = &token[..token.len() - suffix.len()];
    let value: i64 = digits.parse().ok()?;
    Some((value, *unit))
}

/// Parses a number at the start of `tokens`, as either a bare integer
/// (`"2"`, `"+2"`, `"-3"`) or an English number word (`"two"`,
/// `"twenty-one"`, `"twenty one"`). Returns the value and how many tokens
/// it consumed (1, or 2 for a two-word compound like `"twenty one"`).
fn parse_number_phrase(tokens: &[String]) -> Option<(i64, usize)> {
    let first = tokens.first()?;

    if let Ok(n) = first.parse::<i64>() {
        return Some((n, 1));
    }

    if let Some((tens, ones)) = first.split_once('-') {
        let tens_val = word_to_tens(tens)?;
        let ones_val = word_to_ones(ones)?;
        return Some((tens_val + ones_val, 1));
    }

    if let Some(tens_val) = word_to_tens(first) {
        if let Some(ones_val) = tokens.get(1).and_then(|next| word_to_ones(next)) {
            return Some((tens_val + ones_val, 2));
        }
        return Some((tens_val, 1));
    }

    word_to_ones(first).map(|n| (n, 1))
}

/// English number words from zero through twenty (inclusive), i.e. the
/// words that stand for a complete number on their own.
fn word_to_ones(word: &str) -> Option<i64> {
    const ONES: &[&str] = &[
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen",
        "nineteen", "twenty",
    ];
    ONES.iter().position(|&w| w == word).map(|n| n as i64)
}

/// English tens words (twenty through ninety) that can be combined with a
/// ones word, e.g. `"twenty" + "one"` -> 21.
fn word_to_tens(word: &str) -> Option<i64> {
    const TENS: &[(&str, i64)] = &[
        ("twenty", 20),
        ("thirty", 30),
        ("forty", 40),
        ("fifty", 50),
        ("sixty", 60),
        ("seventy", 70),
        ("eighty", 80),
        ("ninety", 90),
    ];
    TENS.iter().find(|(w, _)| *w == word).map(|(_, n)| *n)
}

/// Maps a unit word (singular or plural) to a [`TimeUnit`].
fn parse_unit(word: &str) -> Option<TimeUnit> {
    match word {
        "minute" | "minutes" | "min" | "mins" => Some(TimeUnit::Minute),
        "hour" | "hours" | "hr" | "hrs" => Some(TimeUnit::Hour),
        "day" | "days" => Some(TimeUnit::Day),
        "week" | "weeks" | "wk" | "wks" => Some(TimeUnit::Week),
        "month" | "months" | "mo" | "mos" => Some(TimeUnit::Month),
        "year" | "years" | "yr" | "yrs" => Some(TimeUnit::Year),
        _ => None,
    }
}

/// Applies a single signed offset to `dt`, using calendar-aware arithmetic
/// for months and years so that e.g. adding a month to January 31st lands
/// on a valid date instead of panicking or silently wrapping. Minutes,
/// hours, days, and weeks are exact `chrono::Duration` arithmetic.
fn apply_offset(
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

/// Maps a day-of-week word or abbreviation to a [`chrono::Weekday`].
/// Case is irrelevant since callers always pass already-lowercased tokens.
fn parse_weekday_word(word: &str) -> Option<chrono::Weekday> {
    use chrono::Weekday::*;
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
fn days_until_next(from: chrono::Weekday, target: chrono::Weekday) -> i64 {
    let diff = (target.num_days_from_monday() as i64 - from.num_days_from_monday() as i64)
        .rem_euclid(7);
    if diff == 0 { 7 } else { diff }
}

/// Number of days back from `from` to the most recent occurrence of
/// `target`, strictly in the past (1-7, never 0), mirroring
/// [`days_until_next`] for "previous"/"last".
fn days_since_prev(from: chrono::Weekday, target: chrono::Weekday) -> i64 {
    let diff = (from.num_days_from_monday() as i64 - target.num_days_from_monday() as i64)
        .rem_euclid(7);
    if diff == 0 { 7 } else { diff }
}

/// Resolves a bare day-of-week base, e.g. `"wed"` (next Wednesday, since
/// no modifier was given), `"next wed"`, or `"prev fri"`/`"last fri"`/
/// `"previous fri"`. Returns `None` if `tokens` doesn't match one of
/// these shapes (including because the word isn't a day of the week at
/// all), so the caller falls back to normal keyword/absolute-date parsing.
fn resolve_weekday_base(tokens: &[String], today: NaiveDate) -> Option<NaiveDate> {
    match tokens {
        [word] => {
            let target = parse_weekday_word(word)?;
            Some(today + chrono::Duration::days(days_until_next(today.weekday(), target)))
        }
        [modifier, word] => {
            let target = parse_weekday_word(word)?;
            match modifier.as_str() {
                "next" => {
                    Some(today + chrono::Duration::days(days_until_next(today.weekday(), target)))
                }
                "prev" | "previous" | "last" => {
                    Some(today - chrono::Duration::days(days_since_prev(today.weekday(), target)))
                }
                _ => None,
            }
        }
        _ => None,
    }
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

    parse_absolute_date(trimmed, reference.year())
        .ok_or_else(|| DateExprError::UnrecognizedDate(base.to_string()))
}

/// Tries a series of common date formats against `s`, first with an
/// explicit year and then, for formats that omit one, appending
/// `default_year`.
fn parse_absolute_date(s: &str, default_year: i32) -> Option<NaiveDate> {
    // `s` arrives lowercased (from the tokenizer in `parse_date_expr`), but
    // chrono's textual month specifiers (%B/%b) expect title case, e.g.
    // "July" rather than "july". Title-casing is a no-op for purely
    // numeric formats like "2026-07-08".
    let titled = titlecase(s);

    // 1. Full date with an explicit year. chrono's %Y accepts any number
    // of digits, so a 2-digit year like "28" parses literally as 28 AD;
    // `normalize_short_year` windows anything under 100 back to a sensible
    // 4-digit year (00-68 -> 2000s, 69-99 -> 1900s).
    //
    // "%B %d %Y" / "%b %d %Y" (no comma) are gated on having exactly 3
    // whitespace-separated tokens: chrono treats a space *in the format
    // string* as matching zero or more whitespace *in the input*, so
    // without this guard a bare "April 2028" (2 tokens, meant for the
    // year+month tier below) would parse as day="20"/year="28" — %d
    // grabbing 2 digits and %Y grabbing the rest with no actual space
    // between them.
    let word_count = titled.split_whitespace().count();
    const WITH_YEAR: &[&str] = &[
        "%Y-%m-%d",
        "%m/%d/%Y",
        "%m-%d-%Y",
        "%B %d, %Y",
        "%B %d %Y",
        "%b %d, %Y",
        "%b %d %Y",
        "%d %B %Y",
        "%d %b %Y",
    ];
    for fmt in WITH_YEAR {
        if matches!(*fmt, "%B %d %Y" | "%b %d %Y") && word_count != 3 {
            continue;
        }
        if let Ok(d) = NaiveDate::parse_from_str(&titled, fmt) {
            return Some(normalize_short_year(d));
        }
    }

    // 2. Month and day, year omitted: defaults to `default_year`. Appends
    // it in whichever separator style matches the format being attempted.
    // Tried before tier 3 (year+month) because the two are structurally
    // ambiguous for bare numeric input — "03/05" could be March 5th or
    // March 2005 — and this tier's day-range check (1-31) is what
    // disambiguates: "04/2028" fails here (2028 isn't a valid day) and
    // falls through, while "03/05" succeeds here and stops.
    let candidates: [(String, &str); 6] = [
        (format!("{titled}/{default_year}"), "%m/%d/%Y"),
        (format!("{titled}-{default_year}"), "%m-%d-%Y"),
        (format!("{titled} {default_year}"), "%B %d %Y"),
        (format!("{titled} {default_year}"), "%b %d %Y"),
        (format!("{titled} {default_year}"), "%d %B %Y"),
        (format!("{titled} {default_year}"), "%d %b %Y"),
    ];
    for (candidate, fmt) in candidates {
        if let Ok(d) = NaiveDate::parse_from_str(&candidate, fmt) {
            return Some(d);
        }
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
    if let Some(d) = parse_with_default_day(&titled, "%Y") {
        return Some(normalize_short_year(d));
    }

    None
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
    /// now returns a `NaiveDateTime`.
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
        assert_eq!(parse_date_expr("today", reference()).unwrap(), d(2026, 7, 8));
        assert_eq!(parse_date_expr("Today", reference()).unwrap(), d(2026, 7, 8));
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
        assert_eq!(parse_date_expr("tues", reference()).unwrap(), d(2026, 7, 14));
        assert_eq!(parse_date_expr("thu", reference()).unwrap(), d(2026, 7, 9));
        assert_eq!(parse_date_expr("thurs", reference()).unwrap(), d(2026, 7, 9));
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

    // --- choose_split (unquoted multi-word CLI argument splitting) ---

    fn tokens(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn choose_split_single_token_defaults_start_to_today() {
        let aliases = KeywordAliases::default();
        assert_eq!(
            choose_split(&tokens(&["2028-04-01"]), reference(), &aliases),
            ("today".to_string(), "2028-04-01".to_string())
        );
    }

    #[test]
    fn choose_split_two_tokens_is_start_then_end() {
        let aliases = KeywordAliases::default();
        assert_eq!(
            choose_split(&tokens(&["2026-01-01", "2028-04-01"]), reference(), &aliases),
            ("2026-01-01".to_string(), "2028-04-01".to_string())
        );
    }

    #[test]
    fn choose_split_prefers_balanced_valid_split_date_time_date_time() {
        let aliases = KeywordAliases::default();
        assert_eq!(
            choose_split(&tokens(&["yd", "1600", "td", "2300"]), reference(), &aliases),
            ("yd 1600".to_string(), "td 2300".to_string())
        );
    }

    #[test]
    fn choose_split_uneven_when_only_uneven_split_is_valid() {
        // The exact reported bug: even 2-2 split ("today last" / "tue
        // 1500") is invalid on both sides; only 1-3 ("today" /
        // "last tue 1500") validates.
        let aliases = KeywordAliases::default();
        assert_eq!(
            choose_split(
                &tokens(&["today", "last", "tue", "1500"]),
                reference(),
                &aliases
            ),
            ("today".to_string(), "last tue 1500".to_string())
        );
    }

    #[test]
    fn choose_split_odd_three_tokens_gives_extra_word_to_end() {
        let aliases = KeywordAliases::default();
        assert_eq!(
            choose_split(&tokens(&["yd", "td", "2300"]), reference(), &aliases),
            ("yd".to_string(), "td 2300".to_string())
        );
    }

    #[test]
    fn choose_split_falls_back_to_even_split_when_nothing_validates() {
        // Neither side of any split is a valid expression here; falls
        // back to a plain even split so the caller still gets a
        // deterministic (if ultimately erroring) pair to report on.
        let aliases = KeywordAliases::default();
        let (start, end) = choose_split(
            &tokens(&["not", "a", "date", "at", "all"]),
            reference(),
            &aliases,
        );
        assert_eq!(start, "not a");
        assert_eq!(end, "date at all");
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
        assert_eq!(parse_date_expr("today 1m", reference()).unwrap(), d(2026, 8, 8));
        assert_eq!(parse_date_expr("today 1y", reference()).unwrap(), d(2027, 7, 8));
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
        assert_eq!(err, DateExprError::UnrecognizedDate("not a date".to_string()));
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
        assert_eq!(parse_date_expr("1pm", reference()).unwrap(), dt(2026, 7, 8, 13, 0));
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
        assert_eq!(
            err,
            DateExprError::UnrecognizedTime("25:99".to_string())
        );
    }
}
