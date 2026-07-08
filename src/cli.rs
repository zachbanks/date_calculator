//! Command-line argument definitions.

use crate::duration::OutputFormat as DurationOutputFormat;
use clap::{Parser, ValueEnum};

/// Calculate the human-readable time between two dates (optionally with a
/// time of day).
///
/// Accepts one date expression (END, with START defaulting to today) or
/// two (START and END, in that order). Both accept absolute dates
/// (`2026-07-08`, `07/08/2026`, `July 8, 2026`, `8 July`) as well as
/// relative expressions built from a base (`today`/`td`, `tomorrow`/`tm`/
/// `tmrw`, `yesterday`/`yd`/`yest`, or an absolute date) and zero or more
/// offsets (`plus 2 weeks`, `minus three months`, `10 days ago`, `+2 hours`,
/// or compact shorthand `+2w`, `-3d`, `1m`, `1y`, `+2h`). Offsets and the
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
    /// One date expression (END; START defaults to today) or two
    /// (START and END), e.g. "2026-01-01" or "today minus 3 months".
    ///
    /// `allow_hyphen_values` lets these start with `-` (e.g. "-21y",
    /// "-3d") without clap mistaking them for an option flag.
    #[arg(
        required = true,
        allow_hyphen_values = true,
        num_args = 1..=2,
        value_names = ["START_OR_END", "END"]
    )]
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
    /// Resolves the `(start, end)` date expressions from whatever was
    /// passed positionally: a single argument is END, with START
    /// defaulting to `"today"`; two arguments are START and END in order.
    pub fn start_and_end(&self) -> (&str, &str) {
        match self.dates.as_slice() {
            [end] => ("today", end.as_str()),
            [start, end, ..] => (start.as_str(), end.as_str()),
            [] => unreachable!("clap enforces num_args = 1..=2"),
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
        assert_eq!(cli.start_and_end(), ("today", "2028-04-01"));
    }

    #[test]
    fn two_date_arguments_are_start_then_end_in_order() {
        let cli = Cli::parse_from(["date_calculator", "2026-01-01", "2028-04-01"]);
        assert_eq!(cli.start_and_end(), ("2026-01-01", "2028-04-01"));
    }

    #[test]
    fn single_argument_with_leading_hyphen_is_not_mistaken_for_a_flag() {
        let cli = Cli::parse_from(["date_calculator", "-21y"]);
        assert_eq!(cli.start_and_end(), ("today", "-21y"));
    }
}
