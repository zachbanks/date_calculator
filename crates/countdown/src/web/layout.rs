//! The page shell and the small pieces several pages share: form
//! fields, the "when" line, status chips, and form value conversions.

use crate::model::{Channel, format_channels};
use crate::view::{AlertView, Countdown, TargetView};
use maud::{DOCTYPE, Markup, html};

/// The tabs, by path and label.
const TABS: [(&str, &str); 5] = [
    ("/", "Countdowns"),
    ("/calculator", "Calculator"),
    ("/templates", "Templates"),
    ("/trash", "Trash"),
    ("/settings", "Settings"),
];

/// A full page. `tab` is the path of the active tab.
pub fn page(title: &str, tab: &str, body: Markup) -> Markup {
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { (title) " · countdown" }
                link rel="stylesheet" href="/assets/style.css";
                script src="/assets/htmx.min.js" defer {}
            }
            body hx-boost="true" {
                nav {
                    @for (path, label) in TABS {
                        a href=(path) class=[(path == tab).then_some("on")] { (label) }
                    }
                }
                main { (body) }
            }
        }
    }
}

/// An error line, or nothing.
pub fn error_line(error: Option<&str>) -> Markup {
    html! {
        @if let Some(message) = error { p.error role="alert" { (message) } }
    }
}

/// Help text for alert offsets. `m` is minutes here, unlike dcalc.
pub fn offsets_help() -> Markup {
    html! {
        span.help {
            "Comma-separated, e.g. 30d,7d,1d,0. Units: m (minutes), h, d, w, "
            "mo (months), y. Note: m is minutes here, but dcalc's +1m is a month."
        }
    }
}

/// A labelled text field. An empty `placeholder` is left out.
pub fn text_field(label: &str, name: &str, value: &str, placeholder: &str) -> Markup {
    html! {
        label {
            (label)
            input type="text" name=(name) value=(value)
                placeholder=[(!placeholder.is_empty()).then_some(placeholder)];
        }
    }
}

/// A labelled select with fixed `(value, text)` options.
pub fn choice(name: &str, label: &str, current: &str, options: &[(&str, &str)]) -> Markup {
    html! {
        label { (label)
            select name=(name) {
                @for (value, text) in options {
                    option value=(value) selected[*value == current] { (text) }
                }
            }
        }
    }
}

/// "Wednesday, July 15, 2026 3:00 PM EDT (12:00 PM PDT)".
pub fn when(target: &TargetView) -> Markup {
    html! {
        (target.when)
        @if let Some(original) = &target.when_original { " (" (original) ")" }
    }
}

/// The breakdown line ("2 months, 17 days"), unless it adds nothing.
pub fn breakdown(countdown: &Countdown) -> Markup {
    let text = &countdown.breakdown;
    html! {
        @if !text.is_empty() && *text != countdown.text() { div.breakdown { (text) } }
    }
}

/// An alert's offset as a chip, styled by its status.
pub fn status_chip(alert: &AlertView) -> Markup {
    let channel = alert.channel.display_name();
    html! {
        span class={ "chip " (alert.status.as_str()) }
            title={ (alert.label) " · " (channel) " · " (alert.fire_at_home) } {
            (alert.offset)
        }
    }
}

/// Channels as shown in a form: "ha,pushover", or "none".
pub fn channel_list(channels: &[Channel]) -> String {
    if channels.is_empty() {
        return "none".into();
    }
    format_channels(channels)
}

/// Channels as typed in a form, for the app: `None` when blank
/// (inherit), an empty list for "none".
pub fn channels_field(text: &str) -> Option<String> {
    match text.trim() {
        "" => None,
        "none" => Some(String::new()),
        list => Some(list.to_string()),
    }
}

/// A trimmed value, or `None` when blank (inherit).
pub fn blank_none(text: &str) -> Option<String> {
    Some(text.trim().to_string()).filter(|s| !s.is_empty())
}

/// "yes" or "no" for a select.
pub fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

/// `Some(bool)` for "yes"/"no"; `None` for blank (inherit).
pub fn parse_yes_no(text: &str) -> Option<bool> {
    match text {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}
