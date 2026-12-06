//! The calendar feed: countdowns as iCalendar (RFC 5545) events, for
//! calendar apps that subscribe to a URL.

use crate::model::{Effective, Entry};
use chrono::{DateTime, Duration, Utc};
use chrono_tz::Tz;
use datekit_core::date_expr::ParsedExpr;
use std::fmt::Write;

/// How long a timed event lasts in the calendar.
const TIMED_LENGTH: Duration = Duration::minutes(30);

/// Renders the feed. `public_url` is the web app's base URL; its host
/// names the event UIDs.
pub fn render(
    entries: &[(Entry, Effective)],
    home: Tz,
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
    for (entry, eff) in entries {
        event(&mut out, entry, eff, home, public_url, host, now);
    }
    push(&mut out, "END:VCALENDAR");
    out
}

fn event(
    out: &mut String,
    entry: &Entry,
    eff: &Effective,
    home: Tz,
    public_url: &str,
    host: &str,
    now: DateTime<Utc>,
) {
    push(out, "BEGIN:VEVENT");
    push(out, &format!("UID:countdown-{}@{host}", entry.id));
    push(out, &format!("DTSTAMP:{}", stamp(now)));
    push(out, &format!("LAST-MODIFIED:{}", stamp(entry.updated_at)));
    push(out, &format!("SUMMARY:{}", escape(&entry.title)));
    for line in when(&entry.target(), home) {
        push(out, &line);
    }
    if eff.repeats_yearly {
        push(out, "RRULE:FREQ=YEARLY");
    }
    let mut notes = entry.note.clone();
    for url in &entry.urls {
        let _ = write!(notes, "{}{url}", if notes.is_empty() { "" } else { "\n" });
    }
    if !notes.is_empty() {
        push(out, &format!("DESCRIPTION:{}", escape(&notes)));
    }
    push(out, &format!("URL:{public_url}/entries/{}", entry.id));
    push(out, "TRANSP:TRANSPARENT");
    push(out, "END:VEVENT");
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
    let start = target
        .instant(home)
        .unwrap_or_else(|_| target.local.and_utc());
    vec![
        format!("DTSTART:{}", stamp(start)),
        format!("DTEND:{}", stamp(start + TIMED_LENGTH)),
    ]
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
