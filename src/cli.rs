//! Command-line argument definitions.

use crate::duration::OutputFormat as DurationOutputFormat;
use clap::{Parser, ValueEnum};

/// Calculate the human-readable time between two dates (optionally with a
/// time of day).
///
/// Accepts one date expression (END, with START defaulting to today) or
/// two (START and END, in that order), each as a single quoted argument
/// (`"today minus 3 months"`) or spread across multiple unquoted words
/// that get split evenly in half between START and END — so
/// `yd 1600 td 2300` means START = "yd 1600", END = "td 2300" with no
/// quoting needed. Both accept absolute dates (`2026-07-08`,
/// `07/08/2026`, `July 8, 2026`, `8 July`) as well as relative
/// expressions built from a base (`today`/`td`, `tomorrow`/`tm`/`tmrw`,
/// `yesterday`/`yd`/`yest`, or an absolute date) and zero or more offsets
/// (`plus 2 weeks`, `minus three months`, `10 days ago`, `+2 hours`, or
/// compact shorthand `+2w`, `-3d`, `1m`, `1y`, `+2h`). Offsets and the
/// base may appear in any order, e.g. both `"today plus 2 weeks"` and
/// `"plus 2 weeks today"` work. If an absolute date omits its year, the
/// current year is assumed. Custom keyword aliases can be added via
/// `--config`.
///
/// A time of day can be attached with `at` or `@`, e.g.
/// `"yesterday at 1200"` or `"td @ 1pm"`, in 24-hour (`14:30`, `1430`) or
/// 12-hour (`2pm`, `2:30pm`) form; a bare time with no date (`"1pm"`)
/// implies today. When either side has a time of day, the result includes
/// an hours/minutes breakdown and the resolved start/end are echoed below
/// it, formatted per `--time-format`.
#[derive(Parser, Debug)]
#[command(name = "date_calculator", version, about, long_about = None)]
pub struct Cli {
    /// One or more date/time tokens. A single token is END (START
    /// defaults to today); otherwise they're split evenly in half
    /// between START and END, e.g. "2026-01-01" "2026-12-31", or
    /// unquoted "yd" "1600" "td" "2300" (START = "yd 1600",
    /// END = "td 2300").
    ///
    /// `allow_hyphen_values` lets these start with `-` (e.g. "-21y",
    /// "-3d") without clap mistaking them for an option flag.
    #[arg(required = true, allow_hyphen_values = true, num_args = 1..)]
    dates: Vec<String>,

    /// How to render the result.
    #[arg(short, long, value_enum, default_value_t = Format::Long)]
    pub format: Format,

    /// Clock format used when echoing resolved start/end times (only
    /// shown when a time of day is involved). Input times of day are
    /// always accepted in either form regardless of this setting.
    #[arg(long, value_enum, default_value_t = TimeFormat::Hour24)]
    pub time_format: TimeFormat,

    /// Treat this date (YYYY-MM-DD) as "today" instead of the real current
    /// date. Useful for scripting and testing.
    #[arg(long, value_name = "YYYY-MM-DD")]
    pub reference: Option<String>,

    /// Path to a TOML file of custom date-keyword aliases, e.g.
    /// `2moro = "tomorrow"` under an `[aliases]` table. Defaults to
    /// $DATE_CALCULATOR_CONFIG, then
    /// $XDG_CONFIG_HOME/date_calculator/config.toml, then
    /// ~/.config/date_calculator/config.toml, if present. Unlike the
    /// default lookup, a path given here must exist.
    #[arg(long, value_name = "PATH")]
    pub config: Option<String>,
}

impl Cli {
    /// Resolves the `(start, end)` date expressions from whatever tokens
    /// were passed positionally.
    ///
    /// A single token is END, with START defaulting to `"today"`.
    /// Otherwise the tokens are split evenly in half — first half joined
    /// with spaces is START, second half is END — so a two-word time
    /// like `"1600"` can trail its date without quotes or an explicit
    /// `at`/`@`: `["yd", "1600", "td", "2300"]` becomes
    /// `("yd 1600", "td 2300")`. This also covers the plain two-argument
    /// case (`["START", "END"]` splits 1-and-1) and odd counts (e.g. 3
    /// tokens split 1-and-2, giving the extra word to END).
    pub fn start_and_end(&self) -> (String, String) {
        match self.dates.as_slice() {
            [end] => ("today".to_string(), end.clone()),
            tokens => {
                let split = tokens.len() / 2;
                (tokens[..split].join(" "), tokens[split..].join(" "))
            }
        }
    }
}

/// CLI-facing mirror of [`DurationOutputFormat`].
///
/// Kept as a separate type (rather than deriving `ValueEnum` directly on
/// the domain type in `duration.rs`) so the core library stays free of a
/// CLI-parsing dependency and can be reused by other front ends.
#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum, Default)]
pub enum Format {
    /// e.g. "2 months, 0 days (59 total days)"
    #[default]
    Long,
    /// e.g. "59 days"
    Short,
}

impl From<Format> for DurationOutputFormat {
    fn from(f: Format) -> Self {
        match f {
            Format::Long => DurationOutputFormat::Long,
            Format::Short => DurationOutputFormat::Short,
        }
    }
}

/// Clock style used when echoing a resolved date-time back to the user.
#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum, Default)]
pub enum TimeFormat {
    /// e.g. "2026-07-08 14:30"
    #[default]
    Hour24,
    /// e.g. "2026-07-08 2:30 PM"
    Hour12,
}

impl TimeFormat {
    /// Renders `dt` as `YYYY-MM-DD` followed by a clock time in this
    /// format, e.g. `"2026-07-08 14:30"` or `"2026-07-08 2:30 PM"`.
    pub fn format(self, dt: chrono::NaiveDateTime) -> String {
        match self {
            TimeFormat::Hour24 => dt.format("%Y-%m-%d %H:%M").to_string(),
            TimeFormat::Hour12 => dt.format("%Y-%m-%d %-I:%M %p").to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn single_date_argument_defaults_start_to_today() {
        let cli = Cli::parse_from(["date_calculator", "2028-04-01"]);
        assert_eq!(
            cli.start_and_end(),
            ("today".to_string(), "2028-04-01".to_string())
        );
    }

    #[test]
    fn two_date_arguments_are_start_then_end_in_order() {
        let cli = Cli::parse_from(["date_calculator", "2026-01-01", "2028-04-01"]);
        assert_eq!(
            cli.start_and_end(),
            ("2026-01-01".to_string(), "2028-04-01".to_string())
        );
    }

    #[test]
    fn single_argument_with_leading_hyphen_is_not_mistaken_for_a_flag() {
        let cli = Cli::parse_from(["date_calculator", "-21y"]);
        assert_eq!(
            cli.start_and_end(),
            ("today".to_string(), "-21y".to_string())
        );
    }

    #[test]
    fn four_tokens_split_evenly_into_two_word_start_and_end() {
        let cli = Cli::parse_from(["date_calculator", "yd", "1600", "td", "2300"]);
        assert_eq!(
            cli.start_and_end(),
            ("yd 1600".to_string(), "td 2300".to_string())
        );
    }

    #[test]
    fn six_tokens_split_evenly_into_three_word_start_and_end() {
        let cli = Cli::parse_from([
            "date_calculator",
            "yd",
            "at",
            "1600",
            "td",
            "at",
            "2300",
        ]);
        assert_eq!(
            cli.start_and_end(),
            ("yd at 1600".to_string(), "td at 2300".to_string())
        );
    }

    #[test]
    fn odd_token_count_gives_the_extra_word_to_end() {
        let cli = Cli::parse_from(["date_calculator", "yd", "td", "2300"]);
        assert_eq!(
            cli.start_and_end(),
            ("yd".to_string(), "td 2300".to_string())
        );
    }
}
