//! The dcalc calculation as a library: turn date-expression words into
//! the Start/End/result lines (or From/To lines for an `in <zone>`
//! conversion). Shared by the dcalc CLI and the countdown Calculator tab
//! so the answers match everywhere.

use crate::date_expr::{
    ParseContext, ParsedExpr, choose_split, contains_offset, parse_expr, split_conversion,
};
use crate::duration::{OutputFormat, diff, format_human};
use crate::zone::{Zone, ZoneTable};
use chrono::NaiveDateTime;
use chrono_tz::Tz;

/// Clock style used when echoing a resolved date-time.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum ClockStyle {
    /// e.g. "Wednesday, July 08, 2026 14:30"
    #[default]
    Hour24,
    /// e.g. "Wednesday, July 08, 2026 2:30 PM"
    Hour12,
}

impl ClockStyle {
    /// Renders the compact target form used on an offset calculation's
    /// result line, e.g. `"Wed, Sept 16, 2026"`. A time is appended only
    /// when the calculation carries a time of day.
    pub fn format_projected(self, dt: NaiveDateTime, has_time: bool) -> String {
        // chrono abbreviates September as "Sep"; use the familiar "Sept"
        // spelling in this compact, human-facing result format.
        let date = dt
            .format("%a, %b %-d, %Y")
            .to_string()
            .replace(", Sep ", ", Sept ");

        if has_time {
            format!("{date} {}", self.format_time(dt))
        } else {
            date
        }
    }

    /// Just the clock time: `"14:30"` or `"2:30 PM"`.
    pub fn format_time(self, dt: NaiveDateTime) -> String {
        match self {
            ClockStyle::Hour24 => dt.format("%H:%M").to_string(),
            ClockStyle::Hour12 => dt.format("%-I:%M %p").to_string(),
        }
    }

    /// Renders `dt` as a long-form date (`Weekday, Month DD, YYYY`)
    /// followed by a clock time in this style, e.g.
    /// `"Wednesday, July 08, 2026 14:30"` or
    /// `"Wednesday, July 08, 2026 2:30 PM"`.
    pub fn format(self, dt: NaiveDateTime) -> String {
        format!("{} {}", self.format_date_only(dt), self.format_time(dt))
    }

    /// Renders just `dt`'s date, long-form, with no clock time, e.g.
    /// `"Wednesday, July 08, 2026"`.
    pub fn format_date_only(self, dt: NaiveDateTime) -> String {
        dt.format("%A, %B %d, %Y").to_string()
    }

    /// The full date+time form when `has_time` is set, else date only.
    pub fn render(self, dt: NaiveDateTime, has_time: bool) -> String {
        if has_time {
            self.format(dt)
        } else {
            self.format_date_only(dt)
        }
    }
}

/// What to calculate and how to show it.
pub struct CalcRequest<'a> {
    /// One or more expression words or pre-quoted expressions. A single
    /// one is END, with START = today. A trailing `in <zone>` (as words,
    /// or inside the last one) converts.
    pub tokens: &'a [String],
    /// "Now" as wall-clock time in `home`.
    pub reference: NaiveDateTime,
    pub ctx: &'a ParseContext,
    pub home: Tz,
    pub clock: ClockStyle,
    pub format: OutputFormat,
}

/// The lines dcalc prints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalcOutput {
    Difference {
        start: String,
        end: String,
        result: String,
    },
    Conversion {
        from: String,
        to: String,
    },
}

impl CalcOutput {
    /// The output as dcalc prints it, one string per line, labels
    /// included. The last line is the result.
    pub fn lines(&self) -> Vec<String> {
        match self {
            CalcOutput::Difference { start, end, result } => vec![
                format!("Start: {start}"),
                format!("End:   {end}"),
                result.clone(),
            ],
            CalcOutput::Conversion { from, to } => {
                vec![format!("From: {from}"), format!("To:   {to}")]
            }
        }
    }
}

/// Runs the calculation. Errors are user-facing messages.
pub fn calculate(req: &CalcRequest) -> Result<CalcOutput, String> {
    let (tokens, target) = strip_conversion(req.tokens, &req.ctx.zones)?;

    if let Some(target) = &target
        && let Ok(parsed) = parse_expr(&tokens.join(" "), req.reference, req.ctx)
    {
        return conversion(req, &parsed, target);
    }

    difference(req, &tokens, target.as_ref())
}

/// Splits a trailing `in <zone>` off the tokens, whether it was typed as
/// separate words (`now in UTC`) or inside the last token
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

/// A single expression with `in <zone>`: show it in its own zone (the
/// home zone when it has none) and in the target zone.
fn conversion(req: &CalcRequest, parsed: &ParsedExpr, target: &Zone) -> Result<CalcOutput, String> {
    let instant = parsed.instant(req.home).map_err(|e| e.to_string())?;
    let source = parsed
        .zone
        .clone()
        .unwrap_or_else(|| Zone::region(req.home));
    let render = |zone: &Zone| {
        format!(
            "{} {}",
            req.clock.format(zone.from_utc(instant)),
            zone.abbreviation_at(instant)
        )
    };
    Ok(CalcOutput::Conversion {
        from: render(&source),
        to: render(target),
    })
}

fn difference(
    req: &CalcRequest,
    tokens: &[String],
    target: Option<&Zone>,
) -> Result<CalcOutput, String> {
    let (start_expr, end_expr) = choose_split(tokens, req.reference, req.ctx);
    let start = parse_expr(&start_expr, req.reference, req.ctx)
        .map_err(|e| format!("invalid start date \"{start_expr}\": {e}"))?;
    let end = parse_expr(&end_expr, req.reference, req.ctx)
        .map_err(|e| format!("invalid end date \"{end_expr}\": {e}"))?;

    let start_shown = Shown::new(&start, req.home, target)?;
    let end_shown = Shown::new(&end, req.home, target)?;
    let result = diff(start_shown.local, end_shown.local);
    // A zoned value always names a moment, so always show its clock time.
    let show_time =
        result.has_time || target.is_some() || start.zone.is_some() || end.zone.is_some();

    let rendered = format_human(&result, req.format);
    let result_line = if contains_offset(&end_expr) {
        format!(
            "{} :: {rendered}",
            req.clock.format_projected(end_shown.local, result.has_time)
        )
    } else {
        rendered
    };
    Ok(CalcOutput::Difference {
        start: start_shown.render(req.clock, show_time),
        end: end_shown.render(req.clock, show_time),
        result: result_line,
    })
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

    fn render(&self, clock: ClockStyle, show_time: bool) -> String {
        format!("{}{}", clock.render(self.local, show_time), self.suffix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn render_picks_date_only_or_date_and_time() {
        let dt = NaiveDate::from_ymd_opt(2026, 7, 8)
            .unwrap()
            .and_hms_opt(14, 30, 0)
            .unwrap();
        assert_eq!(
            ClockStyle::Hour24.render(dt, false),
            "Wednesday, July 08, 2026"
        );
        assert_eq!(
            ClockStyle::Hour24.render(dt, true),
            "Wednesday, July 08, 2026 14:30"
        );
        assert_eq!(
            ClockStyle::Hour12.render(dt, true),
            "Wednesday, July 08, 2026 2:30 PM"
        );
    }

    #[test]
    fn projected_format_is_compact_and_keeps_time_when_present() {
        let dt = NaiveDate::from_ymd_opt(2026, 9, 16)
            .unwrap()
            .and_hms_opt(14, 30, 0)
            .unwrap();
        assert_eq!(
            ClockStyle::Hour24.format_projected(dt, false),
            "Wed, Sept 16, 2026"
        );
        assert_eq!(
            ClockStyle::Hour12.format_projected(dt, true),
            "Wed, Sept 16, 2026 2:30 PM"
        );
    }

    #[test]
    fn calculate_gives_dcalc_lines() {
        let reference = NaiveDate::from_ymd_opt(2026, 7, 8)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap();
        let tokens = vec!["yd".to_string(), "+10w".to_string()];
        let out = calculate(&CalcRequest {
            tokens: &tokens,
            reference,
            ctx: &ParseContext::default(),
            home: Tz::America__New_York,
            clock: ClockStyle::Hour24,
            format: OutputFormat::Long,
        })
        .unwrap();
        assert_eq!(
            out.lines(),
            vec![
                "Start: Tuesday, July 07, 2026",
                "End:   Wednesday, September 16, 2026",
                "Wed, Sept 16, 2026 :: 2 months, 9 days (71 total days)",
            ]
        );
    }
}
