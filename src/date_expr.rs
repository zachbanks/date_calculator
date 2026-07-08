//! Parsing of human-readable date expressions.
//!
//! This module turns a free-form string like `"today"`, `"2026-01-01"`,
//! `"today plus 2 weeks"`, or `"minus three months tomorrow"` into a
//! concrete [`chrono::NaiveDate`].
//!
//! An expression is made of two independent pieces, which may be
//! interleaved in any order:
//!
//! 1. Zero or more **offset chunks**, e.g. `"plus 2 weeks"`, `"-3 months"`,
//!    `"two days ago"`, or compact shorthand like `"+2w"`/`"-3d"`/`"1m"`/`"1y"`.
//!    Each chunk is `[operator]? number unit [ago]?`, or a single glued
//!    token `[+-]?number[dwmy]`.
//! 2. A **base date**, which is either a relative keyword or an absolute
//!    date (`2026-07-08`, `07/08/2026`, `July 8, 2026`, `8 July`, ...). If
//!    the base is omitted entirely, it defaults to the reference date
//!    (normally "today"). If an absolute date omits the year, the
//!    reference date's year is used.
//!
//! Relative keywords resolve through [`KeywordAliases`], which comes
//! pre-populated with built-ins (`today`/`now`/`td`,
//! `yesterday`/`yest`/`yd`, `tomorrow`/`tmrw`/`tm`) and can be extended
//! with user-defined aliases loaded from a config file (see
//! [`crate::config`]).
//!
//! Offsets are applied to the base date in the order they appear.

use chrono::{Datelike, Months, NaiveDate};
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

/// A calendar unit that an offset can be expressed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TimeUnit {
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
            DateExprError::DateOverflow => {
                write!(f, "date arithmetic overflowed the representable range")
            }
        }
    }
}

impl std::error::Error for DateExprError {}

/// Parses a human-readable date expression relative to `reference`.
///
/// `reference` stands in for "today" and also supplies the default year
/// for absolute dates that omit one. Passing an explicit reference (rather
/// than always calling [`chrono::Local::now`] internally) keeps this
/// function pure and easy to unit test.
///
/// # Examples
///
/// ```
/// use chrono::NaiveDate;
/// use date_calculator::date_expr::parse_date_expr;
///
/// let reference = NaiveDate::from_ymd_opt(2026, 7, 8).unwrap();
/// assert_eq!(
///     parse_date_expr("today plus 2 weeks", reference).unwrap(),
///     NaiveDate::from_ymd_opt(2026, 7, 22).unwrap()
/// );
/// ```
///
/// Uses only the built-in keyword aliases. To also honor user-defined
/// aliases (e.g. from a config file), use [`parse_date_expr_with_aliases`].
pub fn parse_date_expr(input: &str, reference: NaiveDate) -> Result<NaiveDate, DateExprError> {
    parse_date_expr_with_aliases(input, reference, &KeywordAliases::default())
}

/// Like [`parse_date_expr`], but resolves relative keywords through a
/// caller-supplied [`KeywordAliases`] table instead of just the built-ins.
pub fn parse_date_expr_with_aliases(
    input: &str,
    reference: NaiveDate,
    aliases: &KeywordAliases,
) -> Result<NaiveDate, DateExprError> {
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

    let base_str = base_tokens.join(" ");
    let mut date = parse_base_date(&base_str, reference, aliases)?;

    for (value, unit) in offsets {
        date = apply_offset(date, value, unit)?;
    }

    Ok(date)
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

    // Compact shorthand, e.g. "+2w", "-3d", "1m", "1y": a single token with
    // no space between the (optionally signed) number and a one-letter
    // unit. Tried before the spaced-out forms since a bare "2w" would
    // otherwise fail `parse_number_phrase` (it isn't a plain integer) and
    // fall through anyway, but checking it first avoids that wasted work.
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

/// Parses a compact offset token like `"+2w"`, `"-3d"`, `"1m"`, `"1y"`, or
/// `"-21yrs"`: an optionally-signed integer immediately followed by a unit
/// suffix (single-letter `d`/`w`/`m`/`y`, or a longer abbreviation like
/// `yr`/`yrs`/`wk`/`wks`/`mo`/`mos`, or the full word), with no space
/// between them.
fn parse_compact_offset(token: &str) -> Option<(i64, TimeUnit)> {
    // Longest suffix first, so e.g. "yrs" is matched whole rather than
    // leaving "21yr" + a stray "s" (not that "y" vs "yr" vs "yrs" could
    // actually collide here, since none is a suffix of another, but this
    // keeps the intent explicit and future-proofs new aliases).
    const SUFFIXES: &[(&str, TimeUnit)] = &[
        ("years", TimeUnit::Year),
        ("months", TimeUnit::Month),
        ("weeks", TimeUnit::Week),
        ("days", TimeUnit::Day),
        ("year", TimeUnit::Year),
        ("month", TimeUnit::Month),
        ("week", TimeUnit::Week),
        ("day", TimeUnit::Day),
        ("yrs", TimeUnit::Year),
        ("mos", TimeUnit::Month),
        ("wks", TimeUnit::Week),
        ("yr", TimeUnit::Year),
        ("mo", TimeUnit::Month),
        ("wk", TimeUnit::Week),
        ("y", TimeUnit::Year),
        ("m", TimeUnit::Month),
        ("w", TimeUnit::Week),
        ("d", TimeUnit::Day),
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
        "day" | "days" => Some(TimeUnit::Day),
        "week" | "weeks" | "wk" | "wks" => Some(TimeUnit::Week),
        "month" | "months" | "mo" | "mos" => Some(TimeUnit::Month),
        "year" | "years" | "yr" | "yrs" => Some(TimeUnit::Year),
        _ => None,
    }
}

/// Applies a single signed offset to `date`, using calendar-aware
/// arithmetic for months and years so that e.g. adding a month to
/// January 31st lands on a valid date instead of panicking or silently
/// wrapping.
fn apply_offset(date: NaiveDate, value: i64, unit: TimeUnit) -> Result<NaiveDate, DateExprError> {
    match unit {
        TimeUnit::Day => date
            .checked_add_signed(chrono::Duration::days(value))
            .ok_or(DateExprError::DateOverflow),
        TimeUnit::Week => date
            .checked_add_signed(chrono::Duration::weeks(value))
            .ok_or(DateExprError::DateOverflow),
        TimeUnit::Month => shift_months(date, value),
        TimeUnit::Year => shift_months(date, value * 12),
    }
}

/// Shifts `date` by `months` (positive or negative), clamping day-of-month
/// overflow the way `chrono::Months` does (e.g. Jan 31 + 1 month -> Feb 28/29).
fn shift_months(date: NaiveDate, months: i64) -> Result<NaiveDate, DateExprError> {
    if months >= 0 {
        date.checked_add_months(Months::new(months as u32))
            .ok_or(DateExprError::DateOverflow)
    } else {
        date.checked_sub_months(Months::new((-months) as u32))
            .ok_or(DateExprError::DateOverflow)
    }
}

/// Parses the base-date portion of an expression: either a relative
/// keyword (resolved through `aliases`) or an absolute date, defaulting to
/// `reference`'s year when the absolute date omits one, and defaulting to
/// `reference` itself when the base is empty (i.e. the whole expression
/// was just offsets).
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

    /// Fixed reference date used throughout these tests so results are
    /// deterministic regardless of when the test suite runs.
    fn reference() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 7, 8).unwrap()
    }

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn keyword_today() {
        assert_eq!(parse_date_expr("today", reference()).unwrap(), reference());
        assert_eq!(parse_date_expr("Today", reference()).unwrap(), reference());
        assert_eq!(parse_date_expr("now", reference()).unwrap(), reference());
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

    #[test]
    fn builtin_short_aliases() {
        assert_eq!(parse_date_expr("td", reference()).unwrap(), reference());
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
            reference()
        );
    }

    #[test]
    fn empty_expression_defaults_to_reference() {
        assert_eq!(parse_date_expr("", reference()).unwrap(), reference());
        assert_eq!(parse_date_expr("   ", reference()).unwrap(), reference());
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
}
