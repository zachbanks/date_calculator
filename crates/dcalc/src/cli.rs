//! Command-line argument definitions.

use clap::{Parser, ValueEnum};
use datekit_core::duration::OutputFormat as DurationOutputFormat;

/// Calculate the human-readable time between two dates (optionally with a
/// time of day).
///
/// Accepts one date expression (END, with START defaulting to today) or
/// two (START and END, in that order), each as a single quoted argument
/// (`"today minus 3 months"`) or spread across multiple unquoted words
/// that get split between START and END automatically — so
/// `yd 1600 td 2300` means START = "yd 1600", END = "td 2300", and
/// `today last tue 1500` means START = "today", END = "last tue 1500",
/// with no quoting needed either way. Both accept absolute dates (`2026-07-08`,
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
/// implies today. An ISO-8601-style `T` also glues a date directly to a
/// time with no space, e.g. `12/10T1234` or `2025-12-01T12:23:23`. When
/// either side has a time of day, the result includes an hours/minutes
/// breakdown and the resolved start/end are echoed below it, formatted
/// per `--time-format`.
///
/// A day of the week (`mon`, `tue`, `wed`, `thu`, `fri`, `sat`, `sun`,
/// full names, or single letters `m`/`t`/`w`/`r`/`f`) means the *next*
/// occurrence of that day, even if today already is that day; prefix
/// with `next` for the same meaning explicitly, or `prev`/`previous`/
/// `last` for the most recent past occurrence: `"wed"`, `"next fri"`,
/// `"last tue 1500"`.
///
/// A time can carry a zone: an abbreviation (`9pm PST`, follows daylight
/// saving), an IANA name (`9pm America/Los_Angeles`) or a UTC offset
/// (`9pm UTC-8`). Zoned times are shown in the home zone ($TZ, else the
/// system zone). A trailing `in <zone>` converts to that zone:
/// `9pm PST in UTC`, `now in Asia/Tokyo`.
#[derive(Parser, Debug)]
#[command(
    name = "date_calculator",
    version,
    about,
    long_about = None,
    after_help = "\
EXAMPLES:
    Basic date difference:
        date_calculator 2026-01-01 2026-07-08
        date_calculator 2026-07-08          # START defaults to today

    Relative expressions:
        date_calculator today \"today plus 2 weeks\"
        date_calculator \"today minus three months\" today
        date_calculator \"td -21y\" td       # compact shorthand offset

    Day-of-week keywords (next/prev, abbreviations):
        date_calculator now wed             # now -> next Wednesday
        date_calculator today \"next fri\"
        date_calculator today \"last mon\"
        date_calculator today \"prev tue 1500\"

    Time of day (24h or 12h, at/@ or bare):
        date_calculator \"yesterday at 1200\" today
        date_calculator \"td @ 1pm\" \"td @ 1pm + 2 hours\"
        date_calculator yd 1600 td 2300     # unquoted date+time pairs
        date_calculator --time-format hour12 \"td @ 1pm\" \"td @ 3pm\"
        date_calculator today 12/10T1234    # ISO-style \"T\" separator
        date_calculator today 2025-12-01T12:23:23

    Time zones:
        date_calculator \"td @ 1800\" \"9pm PST\"
        date_calculator 9pm PST in UTC
        date_calculator now in Asia/Tokyo

    Output format:
        date_calculator --format short 2024-06-15 today

    Custom keyword aliases (see --config):
        date_calculator --config ~/.config/date_calculator/config.toml today 2moro
"
)]
pub struct Cli {
    /// One or more date/time tokens. A single token is END (START
    /// defaults to today); otherwise they're split between START and
    /// END — trying each possible split point and picking one where both
    /// sides are valid expressions — e.g. unquoted "yd" "1600" "td"
    /// "2300" becomes START = "yd 1600", END = "td 2300", and "today"
    /// "last" "tue" "1500" becomes START = "today", END = "last tue 1500".
    /// See date_expr::choose_split for the exact algorithm.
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
    /// The raw positional date/time tokens, unsplit. Resolving these into
    /// a `(START, END)` pair requires a reference time and the active
    /// keyword aliases (to validate candidate splits), which aren't
    /// available here — see [`datekit_core::date_expr::choose_split`], called
    /// from `main`.
    pub fn tokens(&self) -> &[String] {
        &self.dates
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
    /// e.g. "Wednesday, July 08, 2026 14:30"
    #[default]
    Hour24,
    /// e.g. "Wednesday, July 08, 2026 2:30 PM"
    Hour12,
}

impl TimeFormat {
    /// Renders the compact target form used on an offset calculation's
    /// result line, e.g. `"Wed, Sept 16, 2026"`. A time is appended only
    /// when the calculation carries a time of day.
    pub fn format_projected(self, dt: chrono::NaiveDateTime, has_time: bool) -> String {
        // chrono abbreviates September as "Sep"; use the familiar "Sept"
        // spelling in this compact, human-facing result format.
        let date = dt
            .format("%a, %b %-d, %Y")
            .to_string()
            .replace(", Sep ", ", Sept ");

        if has_time {
            let time = match self {
                TimeFormat::Hour24 => dt.format("%H:%M").to_string(),
                TimeFormat::Hour12 => dt.format("%-I:%M %p").to_string(),
            };
            format!("{date} {time}")
        } else {
            date
        }
    }

    /// Renders `dt` as a long-form date (`Weekday, Month DD, YYYY`)
    /// followed by a clock time in this format, e.g.
    /// `"Wednesday, July 08, 2026 14:30"` or
    /// `"Wednesday, July 08, 2026 2:30 PM"`.
    pub fn format(self, dt: chrono::NaiveDateTime) -> String {
        match self {
            TimeFormat::Hour24 => dt.format("%A, %B %d, %Y %H:%M").to_string(),
            TimeFormat::Hour12 => dt.format("%A, %B %d, %Y %-I:%M %p").to_string(),
        }
    }

    /// Renders just `dt`'s date, long-form, with no clock time, e.g.
    /// `"Wednesday, July 08, 2026"`. Used when the expression carried no
    /// time of day, so echoing a clock time (always midnight in that
    /// case) wouldn't add information.
    pub fn format_date_only(self, dt: chrono::NaiveDateTime) -> String {
        dt.format("%A, %B %d, %Y").to_string()
    }

    /// Renders `dt` for a Start:/End: echo line: the full date+time form
    /// when `has_time` is set (the expression carried an actual time of
    /// day), or the date-only form otherwise. Centralizes this choice
    /// here, alongside the two renderings it picks between, rather than
    /// leaving the caller to branch on `has_time` itself.
    pub fn render(self, dt: chrono::NaiveDateTime, has_time: bool) -> String {
        if has_time {
            self.format(dt)
        } else {
            self.format_date_only(dt)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn single_date_argument_is_exposed_as_one_token() {
        let cli = Cli::parse_from(["date_calculator", "2028-04-01"]);
        assert_eq!(cli.tokens(), &["2028-04-01".to_string()]);
    }

    #[test]
    fn multiple_arguments_are_exposed_as_separate_tokens() {
        let cli = Cli::parse_from(["date_calculator", "today", "last", "tue", "1500"]);
        assert_eq!(
            cli.tokens(),
            &[
                "today".to_string(),
                "last".to_string(),
                "tue".to_string(),
                "1500".to_string(),
            ]
        );
    }

    #[test]
    fn single_argument_with_leading_hyphen_is_not_mistaken_for_a_flag() {
        let cli = Cli::parse_from(["date_calculator", "-21y"]);
        assert_eq!(cli.tokens(), &["-21y".to_string()]);
    }

    #[test]
    fn render_picks_date_only_or_date_and_time_based_on_has_time() {
        let dt = chrono::NaiveDate::from_ymd_opt(2026, 7, 8)
            .unwrap()
            .and_hms_opt(14, 30, 0)
            .unwrap();
        assert_eq!(
            TimeFormat::Hour24.render(dt, false),
            "Wednesday, July 08, 2026"
        );
        assert_eq!(
            TimeFormat::Hour24.render(dt, true),
            "Wednesday, July 08, 2026 14:30"
        );
        assert_eq!(
            TimeFormat::Hour12.render(dt, true),
            "Wednesday, July 08, 2026 2:30 PM"
        );
    }

    #[test]
    fn projected_format_is_compact_and_keeps_time_when_present() {
        let dt = chrono::NaiveDate::from_ymd_opt(2026, 9, 16)
            .unwrap()
            .and_hms_opt(14, 30, 0)
            .unwrap();
        assert_eq!(
            TimeFormat::Hour24.format_projected(dt, false),
            "Wed, Sept 16, 2026"
        );
        assert_eq!(
            TimeFormat::Hour12.format_projected(dt, true),
            "Wed, Sept 16, 2026 2:30 PM"
        );
    }
}
