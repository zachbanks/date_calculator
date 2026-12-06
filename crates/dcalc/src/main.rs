//! `date_calculator`: a CLI that reports the human-readable time between
//! two dates.
//!
//! Accepts one date expression (END, with START defaulting to today) or
//! two (START and END). Both accept absolute forms (`2026-07-08`,
//! `07/08/2026`, `July 8, 2026`) as well as relative expressions
//! (`today`/`td`, `today plus 2 weeks`, `minus three months`,
//! `10 days ago`, `+2w`, `-3d`, `1m`, `1y`), plus an optional time of day
//! (`yesterday at 1200`, `td @ 1pm + 2 hours`) and time zone (`9pm PST`).
//! `now` is distinct from `today`: it carries the actual current time of
//! day (unless given an explicit time), while `today` (and every other
//! keyword) defaults to midnight. A trailing `in <zone>` converts to that
//! zone. Relative keywords and zone abbreviations are user-configurable
//! via a TOML config file (see `--help` for the lookup path and
//! `--config`). See `date_calculator --help` for the full grammar.

use chrono::{NaiveDate, NaiveDateTime, Utc};
use chrono_tz::Tz;
use clap::Parser;
use datekit_core::calc::{CalcRequest, calculate};
use dcalc::cli::Cli;
use owo_colors::{OwoColorize, Stream, Style};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprint_error(&message);
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let cli = Cli::parse();

    let config = match cli.config.as_deref() {
        Some(path) => dcalc::config::load_from_file(Path::new(path)),
        None => dcalc::config::load_default(),
    }
    .map_err(|e| format!("invalid config: {e}"))?;

    let home = home_zone();
    let reference = resolve_reference(cli.reference.as_deref(), home)
        .map_err(|e| format!("invalid --reference date: {e}"))?;

    let output = calculate(&CalcRequest {
        tokens: cli.tokens(),
        reference,
        ctx: &config.parse,
        home,
        clock: cli.time_format.into(),
        format: cli.format.into(),
    })?;

    let lines = output.lines();
    let (result, context) = lines.split_last().expect("output has a result line");
    for line in context {
        println!("{}", line.if_supports_color(Stream::Stdout, |t| t.dimmed()));
    }
    println!(
        "{}",
        result.if_supports_color(Stream::Stdout, |t| t.style(Style::new().green().bold()))
    );
    Ok(())
}

/// Prints an `error: ...` line to stderr, colored red when the terminal
/// supports it (auto-disabled on non-tty output or when `NO_COLOR` is set).
fn eprint_error(message: &str) {
    eprintln!(
        "{} {message}",
        "error:".if_supports_color(Stream::Stderr, |t| t.style(Style::new().red().bold()))
    );
}

/// The home zone: `$TZ` when it names an IANA zone, else the system's
/// zone, else UTC.
fn home_zone() -> Tz {
    std::env::var("TZ")
        .ok()
        .and_then(|name| name.trim_start_matches(':').parse().ok())
        .or_else(|| iana_time_zone::get_timezone().ok()?.parse().ok())
        .unwrap_or(Tz::UTC)
}

/// Resolves the effective "right now" for this run, as wall-clock time
/// in the home zone: either the real current date and time, or an
/// explicit override from `--reference` (date only, so an override
/// anchors "now" at midnight — deterministic for scripting/testing, same
/// as "today").
fn resolve_reference(
    override_str: Option<&str>,
    home: Tz,
) -> Result<NaiveDateTime, chrono::ParseError> {
    match override_str {
        Some(s) => {
            let date = NaiveDate::parse_from_str(s, "%Y-%m-%d")?;
            Ok(date.and_hms_opt(0, 0, 0).expect("midnight is always valid"))
        }
        None => Ok(Utc::now().with_timezone(&home).naive_local()),
    }
}
