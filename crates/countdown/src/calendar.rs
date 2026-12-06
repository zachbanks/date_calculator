//! The calendar feed: countdowns as iCalendar (RFC 5545) events, for
//! calendar apps that subscribe to a URL.

use crate::model::{Effective, Entry, Settings};
use chrono::{DateTime, Duration, TimeZone, Utc};
use chrono_tz::Tz;
use datekit_core::alert::fire_time;
use datekit_core::date_expr::ParsedExpr;
use std::fmt::Write;

/// How long a timed event lasts in the calendar.
const TIMED_LENGTH: Duration = Duration::minutes(30);

/// What every event in one feed shares.
struct Feed<'a> {
    settings: &'a Settings,
    public_url: &'a str,
    /// Names the event UIDs.
    host: &'a str,
    now: DateTime<Utc>,
}

/// Renders the feed. `public_url` is the web app's base URL; its host
/// names the event UIDs. Each alert becomes an alarm on its event.
pub fn render(
    entries: &[(Entry, Effective)],
    settings: &Settings,
    public_url: &str,
    now: DateTime<Utc>,
) -> String {
    let host = public_url
        .split("://")
        .nth(1)
        .unwrap_or(public_url)
        .split('/')
        .next()
        .unwrap_or("countdown");
    let mut out = String::new();
    for line in [
        "BEGIN:VCALENDAR",
        "VERSION:2.0",
        "PRODID:-//datekit//countdown//EN",
        "CALSCALE:GREGORIAN",
        "METHOD:PUBLISH",
        "X-WR-CALNAME:Countdown",
        "REFRESH-INTERVAL;VALUE=DURATION:PT1H",
        "X-PUBLISHED-TTL:PT1H",
    ] {
        push(&mut out, line);
    }
    let feed = Feed {
        settings,
        public_url,
        host,
        now,
    };
    for (entry, eff) in entries {
        event(&mut out, &feed, entry, eff);
    }
    push(&mut out, "END:VCALENDAR");
    out
}

fn event(out: &mut String, feed: &Feed, entry: &Entry, eff: &Effective) {
    push(out, "BEGIN:VEVENT");
    push(out, &format!("UID:countdown-{}@{}", entry.id, feed.host));
    push(out, &format!("DTSTAMP:{}", stamp(feed.now)));
    push(out, &format!("LAST-MODIFIED:{}", stamp(entry.updated_at)));
    push(out, &format!("SUMMARY:{}", escape(&entry.title)));
    for line in when(&entry.target(), feed.settings.home_zone) {
        push(out, &line);
    }
    if let Some(repeat) = eff.repeat {
        let interval = match repeat.every {
            1 => String::new(),
            n => format!(";INTERVAL={n}"),
        };
        push(out, &format!("RRULE:FREQ={}{interval}", repeat.unit.freq()));
    }
    let mut notes = entry.note.clone();
    for url in &entry.urls {
        let _ = write!(notes, "{}{url}", if notes.is_empty() { "" } else { "\n" });
    }
    if !notes.is_empty() {
        push(out, &format!("DESCRIPTION:{}", escape(&notes)));
    }
    push(
        out,
        &format!("URL:{}/entries/{}", feed.public_url, entry.id),
    );
    push(out, "TRANSP:TRANSPARENT");
    alarms(out, feed.settings, entry, eff);
    push(out, "END:VEVENT");
}

/// One VALARM per alert offset, triggered relative to the event start,
/// so the calendar app reminds at the same moments the alerts fire.
fn alarms(out: &mut String, settings: &Settings, entry: &Entry, eff: &Effective) {
    let target = entry.target();
    let start = start_instant(&target, settings.home_zone);
    for &offset in &eff.offsets {
        let fire = fire_time(&target, offset, settings.home_zone, settings.alert_time);
        push(out, "BEGIN:VALARM");
        push(out, "ACTION:DISPLAY");
        push(
            out,
            &format!("TRIGGER:{}", duration((fire - start).num_seconds())),
        );
        push(out, &format!("DESCRIPTION:{}", escape(&entry.title)));
        push(out, "END:VALARM");
    }
}

/// DTSTART and DTEND: whole days for date-only entries, a UTC instant
/// for timed ones.
fn when(target: &ParsedExpr, home: Tz) -> Vec<String> {
    if !target.has_time {
        let day = target.local.date();
        let next = day.succ_opt().unwrap_or(day);
        return vec![
            format!("DTSTART;VALUE=DATE:{}", day.format("%Y%m%d")),
            format!("DTEND;VALUE=DATE:{}", next.format("%Y%m%d")),
        ];
    }
    let start = start_instant(target, home);
    vec![
        format!("DTSTART:{}", stamp(start)),
        format!("DTEND:{}", stamp(start + TIMED_LENGTH)),
    ]
}

/// When the event starts. An all-day event starts at local midnight
/// (calendar apps place floating dates in the device's zone, normally
/// the home zone).
fn start_instant(target: &ParsedExpr, home: Tz) -> DateTime<Utc> {
    if target.has_time {
        return target
            .instant(home)
            .unwrap_or_else(|_| target.local.and_utc());
    }
    let midnight = target
        .local
        .date()
        .and_hms_opt(0, 0, 0)
        .unwrap_or(target.local);
    home.from_local_datetime(&midnight)
        .earliest()
        .map_or_else(|| midnight.and_utc(), |t| t.with_timezone(&Utc))
}

/// An RFC 5545 duration (3.3.6) for a signed number of seconds: whole
/// days as `P2D`, anything else as `PT15H30M`.
fn duration(seconds: i64) -> String {
    let sign = if seconds < 0 { "-" } else { "" };
    let s = seconds.unsigned_abs();
    if s == 0 {
        return "PT0S".to_string();
    }
    if s.is_multiple_of(86_400) {
        return format!("{sign}P{}D", s / 86_400);
    }
    let mut out = format!("{sign}PT");
    for (n, unit) in [(s / 3600, 'H'), (s / 60 % 60, 'M'), (s % 60, 'S')] {
        if n > 0 {
            let _ = write!(out, "{n}{unit}");
        }
    }
    out
}

fn stamp(t: DateTime<Utc>) -> String {
    t.format("%Y%m%dT%H%M%SZ").to_string()
}

/// Escapes a TEXT value (RFC 5545 3.3.11).
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            c => out.push(c),
        }
    }
    out
}

/// Appends a content line, folded at 75 octets (RFC 5545 3.1).
fn push(out: &mut String, line: &str) {
    let mut width = 0;
    for c in line.chars() {
        let len = c.len_utf8();
        if width + len > 75 {
            out.push_str("\r\n ");
            width = 1;
        }
        out.push(c);
        width += len;
    }
    out.push_str("\r\n");
}
