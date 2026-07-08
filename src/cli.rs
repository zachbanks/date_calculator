//! Command-line argument definitions.

use crate::duration::OutputFormat as DurationOutputFormat;
use clap::{Parser, ValueEnum};

/// Calculate the human-readable time between two dates.
///
/// START and END accept absolute dates (`2026-07-08`, `07/08/2026`,
/// `July 8, 2026`, `8 July`) as well as relative expressions built from a
/// base (`today`/`td`, `tomorrow`/`tm`/`tmrw`, `yesterday`/`yd`/`yest`, or
/// an absolute date) and zero or more offsets (`plus 2 weeks`,
/// `minus three months`, `10 days ago`, or compact shorthand `+2w`, `-3d`,
/// `1m`, `1y`). Offsets and the base may appear in any order, e.g. both
/// `"today plus 2 weeks"` and `"plus 2 weeks today"` work. If an absolute
/// date omits its year, the current year is assumed. Custom keyword
/// aliases can be added via `--config`.
#[derive(Parser, Debug)]
#[command(name = "date_calculator", version, about, long_about = None)]
pub struct Cli {
    /// Start date expression, e.g. "2026-01-01" or "today minus 3 months".
    ///
    /// `allow_hyphen_values` lets this start with `-` (e.g. "-21y",
    /// "-3d") without clap mistaking it for an option flag.
    #[arg(allow_hyphen_values = true)]
    pub start: String,

    /// End date expression, e.g. "2026-12-31" or "today plus 2 weeks".
    #[arg(allow_hyphen_values = true)]
    pub end: String,

    /// How to render the result.
    #[arg(short, long, value_enum, default_value_t = Format::Long)]
    pub format: Format,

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
