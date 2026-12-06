//! Lexing: classifying each whitespace-separated word of an expression
//! into a typed [`TokenKind`] exactly once, up front.
//!
//! This is the piece that replaces the old design's scattered ad-hoc
//! heuristics — e.g. "is this word a weekday?" or "is this word an
//! offset unit?" used to be answered by re-parsing the raw string
//! independently in several different call sites (offset extraction,
//! the implicit-time heuristic, weekday resolution), each of which had
//! to independently agree on what counts as a match. Now every word is
//! classified once, here, and every other module matches on the
//! resulting [`TokenKind`] instead of re-deriving the same classification.
//!
//! Classification is deliberately *context-free*: it only looks at the
//! word in isolation, never at neighboring words or the active
//! [`super::KeywordAliases`] table (aliases are user-configurable at
//! runtime, so "is this word a keyword?" can't be decided at lex time —
//! it's resolved later, in `super`, by looking up the token's original
//! text). A token that doesn't match any structural category (operator,
//! unit, weekday, modifier, compact offset, number) is classified as a
//! plain [`TokenKind::Word`] and carries no payload beyond its original
//! text — later stages re-examine that text as needed (as a keyword
//! candidate, an absolute-date fragment, or an ambiguous bare-digit
//! token that might be a time or a year).

use super::offset::TimeUnit;
use super::time_of_day::parse_military_time;
use super::weekday::parse_weekday_word;
use chrono::Weekday;

/// One lexed word: its original (already-lowercased) text, plus its
/// structural classification. The raw text is always kept, even for
/// structurally-classified tokens, so any fallback path (e.g. rejoining
/// leftover tokens into a string for the absolute-date parser) can
/// always reconstruct the exact original input — classification is
/// purely additional information, never lossy.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct LexToken {
    pub raw: String,
    pub kind: TokenKind,
}

/// The structural category a word was classified into. See the
/// [module docs](self) for why this classification is context-free.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TokenKind {
    /// `"+"` or `"plus"`.
    Plus,
    /// `"-"` or `"minus"`.
    Minus,
    /// `"ago"`.
    Ago,
    /// `"at"` or `"@"`.
    At,
    /// `"next"`.
    Next,
    /// `"prev"`, `"previous"`, or `"last"`.
    Prev,
    /// A day-of-week word or abbreviation.
    Weekday(Weekday),
    /// A calendar/clock unit word (`"day"`, `"weeks"`, `"hr"`, ...).
    Unit(TimeUnit),
    /// A compact glued offset, e.g. `"+2w"`, `"-21yrs"`: already fully
    /// resolved to a signed value and unit at lex time, since it's a
    /// single self-contained token with nothing ambiguous about it.
    CompactOffset(i64, TimeUnit),
    /// A signed or unsigned integer literal, or a single-word English
    /// number (`"two"`), or a hyphenated compound (`"twenty-one"`,
    /// combined into one token right here since the hyphen makes it
    /// unambiguous).
    Number(i64),
    /// An English tens word alone (`"twenty"`..`"ninety"`), which the
    /// offset grammar may combine with an immediately-following
    /// `Number` in 1-9 (from a two-word phrase like `"twenty one"`) or
    /// use standalone.
    TensWord(i64),
    /// Anything else: keyword candidates (`"today"`, `"2moro"`),
    /// absolute-date fragments (`"2026-07-08"`, `"march"`, `"03/05"`),
    /// and ambiguous bare-digit tokens (`"0600"`) that might be a time
    /// or a year depending on context. Resolved later by `super`.
    Word,
}

/// Lowercases and comma-strips `input`, splits it on whitespace, and
/// classifies each resulting word into one or more [`LexToken`]s (see
/// [`lex_word`]).
pub(super) fn lex(input: &str) -> Vec<LexToken> {
    input
        .to_lowercase()
        .replace(',', " ")
        .split_whitespace()
        .flat_map(lex_word)
        .collect()
}

/// Lexes a single whitespace-separated word. Ordinarily this is just one
/// token, but an ISO-8601-style `<date>T<time>` glued word (e.g.
/// `"12/10t1234"`, `"2025-12-01t12:23:23"`) expands into three: the date
/// fragment, a synthetic [`TokenKind::At`] connector, and the time
/// fragment. That lets the rest of the grammar handle it for free — it
/// already knows how to split a date from a time on an explicit `at`/`@`
/// token (see [`super::split_base_and_time`]), regardless of what the
/// date part looks like.
fn lex_word(word: &str) -> Vec<LexToken> {
    if let Some((base, offset)) = split_trailing_offset(word) {
        let mut tokens = lex_word(base);
        tokens.push(LexToken {
            raw: offset.to_string(),
            kind: classify(offset),
        });
        return tokens;
    }
    if let Some((offset, base)) = split_leading_offset(word) {
        let mut tokens = vec![LexToken {
            raw: offset.to_string(),
            kind: classify(offset),
        }];
        tokens.extend(lex_word(base));
        return tokens;
    }
    if let Some((date_part, time_part)) = split_iso_t(word) {
        return vec![
            LexToken {
                raw: date_part.to_string(),
                kind: classify(date_part),
            },
            LexToken {
                raw: "t".to_string(),
                kind: TokenKind::At,
            },
            LexToken {
                raw: time_part.to_string(),
                kind: classify(time_part),
            },
        ];
    }
    vec![LexToken {
        raw: word.to_string(),
        kind: classify(word),
    }]
}

/// Splits a signed compact offset glued to the end of a word, e.g.
/// `"11/24/2026+90d"` -> `("11/24/2026", "+90d")` or `"2026-11-24-90d"` ->
/// `("2026-11-24", "-90d")`. Uses the rightmost `+`/`-` whose right side
/// is a whole compact offset, so the caller can recurse on the left side
/// to peel off a chain (`"td+1m+2w"`). The `-` inside a date never
/// matches, because `"-11"` or `"-24"` has no unit suffix.
fn split_trailing_offset(word: &str) -> Option<(&str, &str)> {
    word.char_indices()
        .filter(|&(i, c)| i > 0 && (c == '+' || c == '-'))
        .map(|(i, _)| word.split_at(i))
        .rfind(|(_, offset)| matches!(classify(offset), TokenKind::CompactOffset(..)))
}

/// Splits a compact offset glued to the front of a word with `+`, e.g.
/// `"90d+11/24/2026"` -> `("90d", "11/24/2026")`. The `+` is only a
/// connector and is dropped. A `-` connector is not accepted here:
/// `"90d-11/24/2026"` has no clear meaning.
fn split_leading_offset(word: &str) -> Option<(&str, &str)> {
    word.char_indices()
        .filter(|&(i, c)| i > 0 && c == '+')
        .map(|(i, _)| (&word[..i], &word[i + 1..]))
        .find(|(offset, base)| {
            !base.is_empty() && matches!(classify(offset), TokenKind::CompactOffset(..))
        })
}

/// Splits a glued `<date>t<time>` word at its `t`, e.g. `"12/10t1234"` ->
/// `("12/10", "1234")` or `"2025-12-01t12:23:23"` -> `("2025-12-01",
/// "12:23:23")`. Only matches when the left side is shaped like a numeric
/// date fragment ([`looks_like_date_fragment`]) and the right side is
/// shaped like a clock time ([`looks_like_time_fragment`]) — narrow
/// enough that it can't collide with an ordinary word that happens to
/// contain a `t`, e.g. a weekday abbreviation (`"sat"`), `"at"` itself, or
/// `"next"`/`"last"` — all of which fail one side of the shape check (an
/// empty or letter-led half).
fn split_iso_t(word: &str) -> Option<(&str, &str)> {
    let (date_part, time_part) = word.split_once('t')?;
    if looks_like_date_fragment(date_part) && looks_like_time_fragment(time_part) {
        Some((date_part, time_part))
    } else {
        None
    }
}

/// Whether `s` is shaped like a numeric absolute-date fragment: non-empty,
/// starting with a digit, and containing only digits, `/`, or `-`.
fn looks_like_date_fragment(s: &str) -> bool {
    !s.is_empty()
        && s.starts_with(|c: char| c.is_ascii_digit())
        && s.chars()
            .all(|c| c.is_ascii_digit() || c == '/' || c == '-')
}

/// Whether `s` is shaped like a clock-time fragment: digits and `:`,
/// optionally followed by an `am`/`pm`/`h`/`hr`/`hrs` suffix (mirroring
/// the forms [`super::time_of_day::parse`] accepts).
fn looks_like_time_fragment(s: &str) -> bool {
    let core = s
        .strip_suffix("hrs")
        .or_else(|| s.strip_suffix("hr"))
        .or_else(|| s.strip_suffix('h'))
        .or_else(|| s.strip_suffix("am"))
        .or_else(|| s.strip_suffix("pm"))
        .unwrap_or(s);
    !core.is_empty() && core.chars().all(|c| c.is_ascii_digit() || c == ':')
}

/// Classifies a single already-lowercased word. See [module docs](self)
/// for why this never looks at neighboring words or external state.
fn classify(word: &str) -> TokenKind {
    match word {
        "+" | "plus" => return TokenKind::Plus,
        "-" | "minus" => return TokenKind::Minus,
        "ago" => return TokenKind::Ago,
        "at" | "@" => return TokenKind::At,
        "next" => return TokenKind::Next,
        "prev" | "previous" | "last" => return TokenKind::Prev,
        _ => {}
    }

    if let Some(w) = parse_weekday_word(word) {
        return TokenKind::Weekday(w);
    }
    if let Some(u) = parse_unit_word(word) {
        return TokenKind::Unit(u);
    }
    if let Some((value, unit)) = parse_compact_offset(word) {
        // An unsigned 3-4 digit hour value that's *also* a valid clock
        // time reads as military-time notation ("2023hrs" -> 20:23), not
        // an offset — see `time_of_day::parse_military_time`'s doc
        // comment. A leading sign is left alone (an explicit "+2023h"
        // still unambiguously means an offset), as are non-Hour units
        // and short hour counts, which never look like a clock time.
        let is_military_time = unit == TimeUnit::Hour
            && !word.starts_with(['+', '-'])
            && parse_military_time(word).is_some();
        if !is_military_time {
            return TokenKind::CompactOffset(value, unit);
        }
    }
    if let Ok(n) = word.parse::<i64>() {
        return TokenKind::Number(n);
    }
    if let Some((tens_word, ones_word)) = word.split_once('-')
        && let (Some(tens), Some(ones)) = (word_to_tens(tens_word), word_to_ones(ones_word))
    {
        return TokenKind::Number(tens + ones);
    }
    if let Some(tens) = word_to_tens(word) {
        return TokenKind::TensWord(tens);
    }
    if let Some(n) = word_to_ones(word) {
        return TokenKind::Number(n);
    }

    TokenKind::Word
}

/// Maps a unit word (singular or plural, or an abbreviation) to a
/// [`TimeUnit`].
fn parse_unit_word(word: &str) -> Option<TimeUnit> {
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

/// English number words from zero through twenty (inclusive), i.e. the
/// words that stand for a complete number on their own.
fn word_to_ones(word: &str) -> Option<i64> {
    const ONES: &[&str] = &[
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
        "twenty",
    ];
    ONES.iter().position(|&w| w == word).map(|n| n as i64)
}

/// English tens words (twenty through ninety) that can be combined with a
/// ones word, e.g. `"twenty"` + `"one"` -> 21.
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

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(input: &str) -> Vec<TokenKind> {
        lex(input).into_iter().map(|t| t.kind).collect()
    }

    #[test]
    fn classifies_operators_and_connectors() {
        assert_eq!(
            kinds("+ - plus minus ago at @"),
            vec![
                TokenKind::Plus,
                TokenKind::Minus,
                TokenKind::Plus,
                TokenKind::Minus,
                TokenKind::Ago,
                TokenKind::At,
                TokenKind::At,
            ]
        );
    }

    #[test]
    fn classifies_modifiers() {
        assert_eq!(
            kinds("next prev previous last"),
            vec![
                TokenKind::Next,
                TokenKind::Prev,
                TokenKind::Prev,
                TokenKind::Prev
            ]
        );
    }

    #[test]
    fn classifies_weekdays() {
        assert_eq!(
            kinds("wed w wednesday"),
            vec![
                TokenKind::Weekday(Weekday::Wed),
                TokenKind::Weekday(Weekday::Wed),
                TokenKind::Weekday(Weekday::Wed),
            ]
        );
    }

    #[test]
    fn classifies_units() {
        assert_eq!(
            kinds("day weeks mo yr"),
            vec![
                TokenKind::Unit(TimeUnit::Day),
                TokenKind::Unit(TimeUnit::Week),
                TokenKind::Unit(TimeUnit::Month),
                TokenKind::Unit(TimeUnit::Year),
            ]
        );
    }

    #[test]
    fn classifies_compact_offsets() {
        assert_eq!(
            kinds("+2w -21yrs"),
            vec![
                TokenKind::CompactOffset(2, TimeUnit::Week),
                TokenKind::CompactOffset(-21, TimeUnit::Year),
            ]
        );
    }

    #[test]
    fn unsigned_military_time_shaped_hour_offsets_stay_word_kind() {
        // "2023hrs" has the compact-offset *shape* (digits + hrs suffix)
        // but is deferred to `Word` instead, since it's also a valid
        // clock time — resolved later, contextually, by
        // `super::split_base_and_time` via `time_of_day::parse`.
        assert_eq!(classify("2023hrs"), TokenKind::Word);
        assert_eq!(classify("0800h"), TokenKind::Word);
    }

    #[test]
    fn signed_or_short_hour_offsets_stay_compact_offset_kind() {
        // A leading sign is explicit offset intent; a short hour count
        // never has the 3-4 digit military-time shape in the first place.
        assert_eq!(
            classify("+2023h"),
            TokenKind::CompactOffset(2023, TimeUnit::Hour)
        );
        assert_eq!(classify("2h"), TokenKind::CompactOffset(2, TimeUnit::Hour));
        assert_eq!(
            classify("24h"),
            TokenKind::CompactOffset(24, TimeUnit::Hour)
        );
    }

    #[test]
    fn classifies_numbers_digit_and_word_forms() {
        assert_eq!(
            kinds("2 +2 -3 two twenty-one"),
            vec![
                TokenKind::Number(2),
                TokenKind::Number(2),
                TokenKind::Number(-3),
                TokenKind::Number(2),
                TokenKind::Number(21),
            ]
        );
    }

    #[test]
    fn classifies_tens_word_standalone() {
        assert_eq!(kinds("twenty"), vec![TokenKind::TensWord(20)]);
    }

    #[test]
    fn keyword_candidates_and_absolute_date_fragments_are_word_kind() {
        // Keyword resolution is deferred (aliases aren't known at lex
        // time), and absolute-date fragments have no dedicated token
        // kind — both stay `Word`, with the original text preserved on
        // `raw` for later re-parsing.
        let tokens = lex("2026-07-08 today april");
        assert!(tokens.iter().all(|t| t.kind == TokenKind::Word));
        assert_eq!(
            tokens.iter().map(|t| t.raw.as_str()).collect::<Vec<_>>(),
            vec!["2026-07-08", "today", "april"]
        );
    }

    #[test]
    fn ambiguous_bare_digits_classify_as_number_but_keep_raw_text() {
        // "0600" is structurally a plain integer (600) at lex time — the
        // year-vs-time ambiguity is resolved later, contextually, in
        // `super::split_base_and_time`, using the preserved `raw` text
        // (which keeps the leading zero the parsed i64 value doesn't).
        let tokens = lex("0600");
        assert_eq!(tokens[0].kind, TokenKind::Number(600));
        assert_eq!(tokens[0].raw, "0600");
    }

    #[test]
    fn iso_t_glued_date_time_expands_into_date_at_time() {
        // "12/10t1234" -> ["12/10", At, "1234"], matching what "12/10 at
        // 1234" would lex to (the At token is what lets
        // `split_base_and_time` split it, for free).
        assert_eq!(
            kinds("12/10t1234"),
            vec![TokenKind::Word, TokenKind::At, TokenKind::Number(1234)]
        );
        let tokens = lex("12/10t1234");
        assert_eq!(
            tokens.iter().map(|t| t.raw.as_str()).collect::<Vec<_>>(),
            vec!["12/10", "t", "1234"]
        );
    }

    #[test]
    fn iso_t_glued_full_datetime_with_seconds() {
        let tokens = lex("2025-12-01t12:23:23");
        assert_eq!(
            tokens.iter().map(|t| t.raw.as_str()).collect::<Vec<_>>(),
            vec!["2025-12-01", "t", "12:23:23"]
        );
        assert_eq!(tokens[1].kind, TokenKind::At);
    }

    #[test]
    fn iso_t_glued_time_with_am_pm_or_military_suffix() {
        assert_eq!(
            lex("12/10t2pm")
                .iter()
                .map(|t| t.raw.as_str())
                .collect::<Vec<_>>(),
            vec!["12/10", "t", "2pm"]
        );
        assert_eq!(
            lex("12/17t2023hrs")
                .iter()
                .map(|t| t.raw.as_str())
                .collect::<Vec<_>>(),
            vec!["12/17", "t", "2023hrs"]
        );
    }

    #[test]
    fn words_containing_t_without_the_iso_shape_stay_single_tokens() {
        // Weekday abbreviations, "at" itself, and "next"/"last" all
        // contain a 't' but don't have a date-shaped left half and a
        // non-empty time-shaped right half, so they lex as normal.
        for word in ["sat", "saturday", "at", "next", "last", "today"] {
            assert_eq!(lex(word).len(), 1, "{word:?} should lex as one token");
        }
    }

    #[test]
    fn trailing_glued_offset_splits_off_the_base() {
        let raws = |s: &str| lex(s).into_iter().map(|t| t.raw).collect::<Vec<_>>();
        assert_eq!(raws("11/24/2026+90d"), vec!["11/24/2026", "+90d"]);
        assert_eq!(raws("2026-11-24-90d"), vec!["2026-11-24", "-90d"]);
        assert_eq!(raws("td+1m+2w"), vec!["td", "+1m", "+2w"]);
        assert_eq!(raws("12/10t1234+2h"), vec!["12/10", "t", "1234", "+2h"]);
        assert_eq!(
            kinds("11/24/2026+90d"),
            vec![TokenKind::Word, TokenKind::CompactOffset(90, TimeUnit::Day)]
        );
    }

    #[test]
    fn leading_glued_offset_drops_the_plus_connector() {
        assert_eq!(
            lex("90d+11/24/2026")
                .into_iter()
                .map(|t| t.raw)
                .collect::<Vec<_>>(),
            vec!["90d", "11/24/2026"]
        );
        assert_eq!(
            kinds("90d+11/24/2026"),
            vec![TokenKind::CompactOffset(90, TimeUnit::Day), TokenKind::Word]
        );
    }

    #[test]
    fn plain_dates_and_lone_offsets_do_not_split() {
        // The dashes in a date are never followed by a unit suffix, and a
        // sign at the start of a word belongs to the offset itself.
        for word in [
            "2026-11-24",
            "07-08-2026",
            "2028-04",
            "-3d",
            "+2w",
            "twenty-one",
        ] {
            assert_eq!(lex(word).len(), 1, "{word:?} should lex as one token");
        }
        // A "-" connector before a date has no clear meaning: no split.
        assert_eq!(lex("90d-11/24/2026").len(), 1);
    }

    #[test]
    fn no_collision_between_weekday_and_unit_or_offset_shapes() {
        // Bare single-letter weekday abbreviations must never be
        // misclassified as offset/unit shorthand, since those require a
        // digit prefix ("2w") that these lack entirely.
        for w in ["m", "t", "w", "r", "f", "sa", "su"] {
            assert!(matches!(classify(w), TokenKind::Weekday(_)), "{w:?}");
        }
    }
}
