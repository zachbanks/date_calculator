//! The clock banner on the Countdowns page: the time with seconds, the
//! date and the home zone, plus UTC (Zulu) time. Rendered on the server
//! so it is right before app.js starts ticking it.

use crate::view::EntryView;
use chrono::{DateTime, Datelike, Offset, Utc};
use chrono_tz::Tz;
use maud::{Markup, html};

/// The banner for `now` in the home zone, with the soonest upcoming
/// entry, if any, counting down beside it.
pub fn banner(now: DateTime<Utc>, home: Tz, next: Option<&EntryView>) -> Markup {
    let local = now.with_timezone(&home);
    let iso = now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let week = local.iso_week().week();
    html! {
        section.clock data-zone=(home.name()) data-now=(iso) aria-label="Current Time" {
            div.clock-face data-copy-live title="Click to Copy the Time" {
                span.clock-hm { (local.format("%H:%M")) }
                span.clock-sec { ":" (local.format("%S")) }
                span.clock-ampm {}
            }
            div.clock-info {
                div.clock-date data-copy-live title="Click to Copy the Date" {
                    (local.format("%A, %B %-d, %Y"))
                }
                div.clock-zone {
                    span.clock-abbr { (local.format("%Z")) }
                    span.sep { "·" }
                    span.clock-offset { (utc_offset(local.offset().fix().local_minus_utc())) }
                    span.sep { "·" }
                    span { (home.name()) }
                }
                div.clock-meta {
                    span.clock-zulu-label { "Zulu" }
                    span.clock-zulu { (now.format("%H:%M:%SZ")) }
                    span.sep { "·" }
                    span.clock-doy { "Day " (local.ordinal()) }
                    span.sep { "·" }
                    span.clock-week { "Week " (week) }
                    button.clock-mode.plain.small type="button" title="Switch 12 / 24 Hour" { "12 / 24" }
                }
            }
            @if let Some(entry) = next { (next_up(entry, now)) }
        }
    }
}

/// "Next Up · Dentist · 4d 03:49:12", ticked by app.js.
fn next_up(entry: &EntryView, now: DateTime<Utc>) -> Markup {
    let target = entry
        .target
        .instant
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    html! {
        a.clock-next href={ "/entries/" (entry.id) } data-target=(target) {
            span.clock-next-label { "Next Up" }
            span.clock-next-title { (entry.title) }
            span.clock-next-left { (time_left((entry.target.instant - now).num_seconds())) }
        }
    }
}

/// "4d 03:49:12", the form app.js's countdownText ticks; past reads 0.
fn time_left(seconds: i64) -> String {
    let s = seconds.max(0);
    let clock = format!("{:02}:{:02}:{:02}", s / 3600 % 24, s / 60 % 60, s % 60);
    match s / 86_400 {
        0 => clock,
        days => format!("{days}d {clock}"),
    }
}

/// The soonest entry that hasn't happened yet.
pub fn soonest(entries: &[EntryView], now: DateTime<Utc>) -> Option<&EntryView> {
    entries
        .iter()
        .filter(|e| e.target.instant > now)
        .min_by_key(|e| e.target.instant)
}

/// "UTC−4", "UTC+5:30", "UTC±0".
fn utc_offset(seconds: i32) -> String {
    let sign = match seconds {
        s if s > 0 => "+",
        s if s < 0 => "−",
        _ => "±",
    };
    let minutes = seconds.unsigned_abs() / 60;
    match minutes % 60 {
        0 => format!("UTC{sign}{}", minutes / 60),
        m => format!("UTC{sign}{}:{m:02}", minutes / 60),
    }
}
