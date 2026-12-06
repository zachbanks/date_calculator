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
use datekit_core::date_expr::{
    ParseContext, ParsedExpr, choose_split, contains_offset, parse_expr, split_conversion,
};
use datekit_core::duration::{diff, format_human};
use datekit_core::zone::{Zone, ZoneTable};
use dcalc::cli::{Cli, TimeFormat};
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
    let ctx = &config.parse;

    let home = home_zone();
    let reference = resolve_reference(cli.reference.as_deref(), home)
        .map_err(|e| format!("invalid --reference date: {e}"))?;

    let (tokens, target) = strip_conversion(cli.tokens(), &ctx.zones)?;
    let tokens = tokens.as_slice();

    if let Some(target) = &target
        && let Ok(parsed) = parse_expr(&tokens.join(" "), reference, ctx)
    {
        return print_conversion(cli.time_format, &parsed, home, target);
    }

    print_difference(&cli, tokens, reference, ctx, home, target.as_ref())
}

/// Splits a trailing `in <zone>` off the arguments, whether it was typed
/// as separate words (`now in UTC`) or inside the last quoted argument
/// (`"9pm PST in UTC"`).
fn strip_conversion(
    tokens: &[String],
    zones: &ZoneTable,
) -> Result<(Vec<String>, Option<Zone>), String> {
    let (rest, target) = split_conversion(tokens, zones).map_err(|e| e.to_string())?;
    if target.is_some() {
        return Ok((rest.to_vec(), target));
    }
    let Some((last, before)) = tokens.split_last() else {
        return Ok((tokens.to_vec(), None));
    };
    let words: Vec<String> = last.split_whitespace().map(String::from).collect();
    let (head, target) = split_conversion(&words, zones).map_err(|e| e.to_string())?;
    let mut out = before.to_vec();
    out.push(head.join(" "));
    Ok((out, target))
}

/// `<expr> in <zone>` with a single expression: show it in its own zone
/// (the home zone when it has none) and in the target zone.
fn print_conversion(
    time_format: TimeFormat,
    parsed: &ParsedExpr,
    home: Tz,
    target: &Zone,
) -> Result<(), String> {
    let instant = parsed.instant(home).map_err(|e| e.to_string())?;
    let source = parsed.zone.clone().unwrap_or_else(|| Zone::region(home));
    let render = |zone: &Zone| {
        format!(
            "{} {}",
            time_format.format(zone.from_utc(instant)),
            zone.abbreviation_at(instant)
        )
    };
    println!("{}", dimmed(format!("From: {}", render(&source))));
    println!("{}", result_style(format!("To:   {}", render(target))));
    Ok(())
}

fn print_difference(
    cli: &Cli,
    tokens: &[String],
    reference: NaiveDateTime,
    ctx: &ParseContext,
    home: Tz,
    target: Option<&Zone>,
) -> Result<(), String> {
    let (start_expr, end_expr) = choose_split(tokens, reference, ctx);
    let start = parse_expr(&start_expr, reference, ctx)
        .map_err(|e| format!("invalid start date \"{start_expr}\": {e}"))?;
    let end = parse_expr(&end_expr, reference, ctx)
        .map_err(|e| format!("invalid end date \"{end_expr}\": {e}"))?;

    let start_shown = Shown::new(&start, home, target)?;
    let end_shown = Shown::new(&end, home, target)?;
    let result = diff(start_shown.local, end_shown.local);
    // A zoned value always names a moment, so always show its clock time.
    let show_time =
        result.has_time || target.is_some() || start.zone.is_some() || end.zone.is_some();

    let time_format = cli.time_format;
    println!(
        "{}",
        dimmed(format!(
            "Start: {}",
            start_shown.render(time_format, show_time)
        ))
    );
    println!(
        "{}",
        dimmed(format!(
            "End:   {}",
            end_shown.render(time_format, show_time)
        ))
    );

    let rendered = format_human(&result, cli.format.into());
    let result_line = if contains_offset(&end_expr) {
        format!(
            "{} :: {rendered}",
            time_format.format_projected(end_shown.local, result.has_time)
        )
    } else {
        rendered
    };
    println!("{}", result_style(result_line));
    Ok(())
}

/// One side of a difference as displayed: the wall-clock time in the
/// display zone (the `in <zone>` target, else home), plus a label.
struct Shown {
    local: NaiveDateTime,
    suffix: String,
}

impl Shown {
    fn new(parsed: &ParsedExpr, home: Tz, target: Option<&Zone>) -> Result<Shown, String> {
        let instant = parsed.instant(home).map_err(|e| e.to_string())?;
        Ok(match (target, &parsed.zone) {
            (Some(target), _) => Shown {
                local: target.from_utc(instant),
                suffix: format!(" {}", target.abbreviation_at(instant)),
            },
            // Home time first, then the time as written in its own zone.
            (None, Some(zone)) => Shown {
                local: instant.with_timezone(&home).naive_local(),
                suffix: format!(
                    " ({} {})",
                    zone.from_utc(instant).format("%H:%M"),
                    zone.abbreviation_at(instant)
                ),
            },
            (None, None) => Shown {
                local: parsed.local,
                suffix: String::new(),
            },
        })
    }

    fn render(&self, time_format: TimeFormat, show_time: bool) -> String {
        format!(
            "{}{}",
            time_format.render(self.local, show_time),
            self.suffix
        )
    }
}

fn dimmed(s: String) -> String {
    s.if_supports_color(Stream::Stdout, |t| t.dimmed())
        .to_string()
}

fn result_style(s: String) -> String {
    s.if_supports_color(Stream::Stdout, |t| t.style(Style::new().green().bold()))
        .to_string()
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
