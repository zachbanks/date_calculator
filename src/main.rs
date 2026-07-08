//! `date_calculator`: a CLI that reports the human-readable time between
//! two dates.
//!
//! Both dates accept absolute forms (`2026-07-08`, `07/08/2026`,
//! `July 8, 2026`) as well as relative expressions (`today`/`td`,
//! `today plus 2 weeks`, `minus three months`, `10 days ago`, `+2w`,
//! `-3d`, `1m`, `1y`). Relative keywords are user-configurable via a TOML
//! config file (see `--help` for the lookup path and `--config`). See
//! `date_calculator --help` for the full grammar.

use chrono::NaiveDate;
use clap::Parser;
use date_calculator::cli::Cli;
use date_calculator::date_expr::parse_date_expr_with_aliases;
use date_calculator::duration::{diff, format_human};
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

    let start = match parse_date_expr_with_aliases(&cli.start, reference, &aliases) {
        Ok(date) => date,
        Err(e) => {
            eprint_error(&format!("invalid start date \"{}\": {e}", cli.start));
            return ExitCode::FAILURE;
        }
    };

    let end = match parse_date_expr_with_aliases(&cli.end, reference, &aliases) {
        Ok(date) => date,
        Err(e) => {
            eprint_error(&format!("invalid end date \"{}\": {e}", cli.end));
            return ExitCode::FAILURE;
        }
    };

    let result = diff(start, end);
    let rendered = format_human(&result, cli.format.into());
    println!(
        "{}",
        rendered.if_supports_color(Stream::Stdout, |t| t.style(Style::new().green().bold()))
    );

    if !result.in_order {
        println!(
            "{}",
            "(note: end date is before start date)"
                .if_supports_color(Stream::Stdout, |t| t.yellow())
        );
    }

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

/// Resolves the effective "today" for this run: either the real current
/// date, or an explicit override from `--reference`.
fn resolve_reference(override_str: Option<&str>) -> Result<NaiveDate, chrono::ParseError> {
    match override_str {
        Some(s) => NaiveDate::parse_from_str(s, "%Y-%m-%d"),
        None => Ok(chrono::Local::now().date_naive()),
    }
}
