//! `date_calculator`: a CLI that reports the human-readable time between
//! two dates.
//!
//! Accepts one date expression (END, with START defaulting to today) or
//! two (START and END). Both accept absolute forms (`2026-07-08`,
//! `07/08/2026`, `July 8, 2026`) as well as relative expressions
//! (`today`/`td`, `today plus 2 weeks`, `minus three months`,
//! `10 days ago`, `+2w`, `-3d`, `1m`, `1y`), plus an optional time of day
//! (`yesterday at 1200`, `td @ 1pm + 2 hours`). `now` is distinct from
//! `today`: it carries the actual current time of day (unless given an
//! explicit time), while `today` (and every other keyword) defaults to
//! midnight. Relative keywords are user-configurable via a TOML config
//! file (see `--help` for the lookup path and `--config`). See
//! `date_calculator --help` for the full grammar.

use chrono::{NaiveDate, NaiveDateTime};
use clap::Parser;
use date_calculator::cli::{Cli, Format};
use date_calculator::date_expr::{choose_split, parse_date_expr_with_aliases};
use date_calculator::duration::{diff, format_breakdown, format_total};
use owo_colors::{OwoColorize, Stream, Style};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let cli = Cli::parse();

    let aliases = match cli.config.as_deref() {
        Some(path) => date_calculator::config::load_from_file(Path::new(path)),
        None => date_calculator::config::load_default(),
    };
    let aliases = match aliases {
        Ok(aliases) => aliases,
        Err(e) => {
            eprint_error(&format!("invalid config: {e}"));
            return ExitCode::FAILURE;
        }
    };

    let reference = match resolve_reference(cli.reference.as_deref()) {
        Ok(date) => date,
        Err(e) => {
            eprint_error(&format!("invalid --reference date: {e}"));
            return ExitCode::FAILURE;
        }
    };

    let (start_expr, end_expr) = choose_split(cli.tokens(), reference, &aliases);

    let start = match parse_date_expr_with_aliases(&start_expr, reference, &aliases) {
        Ok(date) => date,
        Err(e) => {
            eprint_error(&format!("invalid start date \"{start_expr}\": {e}"));
            return ExitCode::FAILURE;
        }
    };

    let end = match parse_date_expr_with_aliases(&end_expr, reference, &aliases) {
        Ok(date) => date,
        Err(e) => {
            eprint_error(&format!("invalid end date \"{end_expr}\": {e}"));
            return ExitCode::FAILURE;
        }
    };

    let result = diff(start, end);
    let bold_green = |s: String| {
        s.if_supports_color(Stream::Stdout, |t| t.style(Style::new().green().bold()))
            .to_string()
    };

    // `Short` format has no separate breakdown line — it's nothing but
    // the total, which is printed last (see below) alongside Start/End.
    if cli.format == Format::Long {
        println!("{}", bold_green(format_breakdown(&result)));
    }

    let dimmed = |s: String| {
        s.if_supports_color(Stream::Stdout, |t| t.dimmed())
            .to_string()
    };
    let start_rendered = cli.time_format.render(start, result.has_time);
    let end_rendered = cli.time_format.render(end, result.has_time);
    println!("{}", dimmed(format!("Start: {start_rendered}")));
    println!("{}", dimmed(format!("End:   {end_rendered}")));

    println!("{}", bold_green(format_total(&result, cli.format.into())));

    ExitCode::SUCCESS
}

/// Prints an `error: ...` line to stderr, colored red when the terminal
/// supports it (auto-disabled on non-tty output or when `NO_COLOR` is set).
fn eprint_error(message: &str) {
    eprintln!(
        "{} {message}",
        "error:".if_supports_color(Stream::Stderr, |t| t.style(Style::new().red().bold()))
    );
}

/// Resolves the effective "right now" for this run: either the real
/// current date and time, or an explicit override from `--reference`
/// (date only, so an override anchors "now" at midnight — deterministic
/// for scripting/testing, same as "today").
fn resolve_reference(override_str: Option<&str>) -> Result<NaiveDateTime, chrono::ParseError> {
    match override_str {
        Some(s) => {
            let date = NaiveDate::parse_from_str(s, "%Y-%m-%d")?;
            Ok(date.and_hms_opt(0, 0, 0).expect("midnight is always valid"))
        }
        None => Ok(chrono::Local::now().naive_local()),
    }
}
