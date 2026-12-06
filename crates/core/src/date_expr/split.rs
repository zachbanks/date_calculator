//! Splitting a list of unquoted CLI word tokens into a `(START, END)`
//! pair of expression strings.

use super::aliases::KeywordAliases;
use super::parse_date_expr_with_aliases;
use chrono::NaiveDateTime;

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

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn reference() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 7, 8)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap()
    }

    fn tokens(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn single_token_defaults_start_to_today() {
        let aliases = KeywordAliases::default();
        assert_eq!(
            choose_split(&tokens(&["2028-04-01"]), reference(), &aliases),
            ("today".to_string(), "2028-04-01".to_string())
        );
    }

    #[test]
    fn two_tokens_is_start_then_end() {
        let aliases = KeywordAliases::default();
        assert_eq!(
            choose_split(
                &tokens(&["2026-01-01", "2028-04-01"]),
                reference(),
                &aliases
            ),
            ("2026-01-01".to_string(), "2028-04-01".to_string())
        );
    }

    #[test]
    fn prefers_balanced_valid_split_date_time_date_time() {
        let aliases = KeywordAliases::default();
        assert_eq!(
            choose_split(
                &tokens(&["yd", "1600", "td", "2300"]),
                reference(),
                &aliases
            ),
            ("yd 1600".to_string(), "td 2300".to_string())
        );
    }

    #[test]
    fn uneven_when_only_uneven_split_is_valid() {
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
    fn odd_three_tokens_gives_extra_word_to_end() {
        let aliases = KeywordAliases::default();
        assert_eq!(
            choose_split(&tokens(&["yd", "td", "2300"]), reference(), &aliases),
            ("yd".to_string(), "td 2300".to_string())
        );
    }

    #[test]
    fn falls_back_to_even_split_when_nothing_validates() {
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
}
