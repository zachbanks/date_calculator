//! The page shell and the small pieces several pages share: form
//! fields, the "when" line, status chips, and form value conversions.

use crate::model::{Channel, format_channels};
use crate::view::{AlertView, Countdown, TargetView};
use maud::{DOCTYPE, Markup, html};

/// The tabs: path, label, and the key after `g` that opens it.
const TABS: [(&str, &str, &str); 5] = [
    ("/", "Countdowns", "c"),
    ("/calculator", "Calculator", "k"),
    ("/templates", "Templates", "t"),
    ("/trash", "Trash", "r"),
    ("/settings", "Settings", "s"),
];

/// Words kept lowercase inside a title.
const SMALL_WORDS: [&str; 10] = ["a", "an", "and", "at", "for", "in", "of", "on", "the", "to"];

/// htmx swaps in a 422 page too (a form shown again with its error);
/// by default it drops every 4xx response.
const HTMX_CONFIG: &str = r#"{"responseHandling":[{"code":"204","swap":false},{"code":"[23]..","swap":true},{"code":"422","swap":true},{"code":"[45]..","swap":false,"error":true}]}"#;

/// A full page. `tab` is the path of the active tab.
pub fn page(title: &str, tab: &str, body: Markup) -> Markup {
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover";
                meta name="theme-color" content="#0e1012";
                meta name="htmx-config" content=(HTMX_CONFIG);
                title { (title) " · Countdown" }
                link rel="icon" type="image/svg+xml" href=(super::assets::url("favicon.svg"));
                link rel="apple-touch-icon" href=(super::assets::url("apple-touch-icon.png"));
                link rel="stylesheet" href=(super::assets::url("style.css"));
                link rel="stylesheet" href="/theme.css";
                script src=(super::assets::url("htmx.min.js")) defer {}
                script src=(super::assets::url("app.js")) defer {}
            }
            body hx-boost="true" {
                header.top {
                    a.brand href="/" {
                        img.mark src=(super::assets::url("favicon.svg")) alt="" width="22" height="22";
                        "Countdown"
                    }
                    nav.tabs {
                        @for (path, label, key) in TABS {
                            a href=(path) class=[(path == tab).then_some("on")]
                                title={ (label) " (G then " (key.to_uppercase()) ")" } { (label) }
                        }
                    }
                    button.cmdk type="button" data-palette-open title="Command Bar (⌘K)" {
                        span { "Search or Run" } kbd { "⌘K" }
                    }
                }
                main { (body) }
                (dialogs())
            }
        }
    }
}

/// The command bar and the shortcut sheet; app.js drives both.
fn dialogs() -> Markup {
    let keys: [(&str, &str); 15] = [
        ("⌘K", "Command Bar"),
        ("N or /", "New Countdown"),
        ("J / K or ↓ / ↑", "Select Next / Previous Card"),
        ("Enter", "Open Selected"),
        ("E", "Edit"),
        ("Shift J / Shift K", "Move Card Down / Up"),
        ("A", "Archive"),
        ("#", "Move to Trash"),
        ("U", "Undo"),
        ("G then C, K, T, R, S", "Go to a Tab"),
        ("Esc", "Close or Leave a Field"),
        ("⌘Enter", "Save a Form"),
        ("B", "Back to Countdowns"),
        ("R", "Show / Hide the Syntax Reference"),
        ("?", "This Sheet"),
    ];
    html! {
        dialog #palette aria-label="Command Bar" {
            input #palette-input type="text" autocomplete="off" spellcheck="false"
                placeholder="Type a command, a countdown, or a new entry";
            ul #palette-list role="listbox" {}
            div.palette-foot { kbd { "↑↓" } " Move " kbd { "Enter" } " Run " kbd { "Esc" } " Close" }
        }
        dialog #shortcuts aria-label="Keyboard Shortcuts" {
            h2 { "Keyboard Shortcuts" }
            dl.keys { @for (key, what) in keys { dt { kbd { (key) } } dd { (what) } } }
            form method="dialog" { button type="submit" { "Close" } }
        }
    }
}

/// "7 days before" as "7 Days Before"; small inner words stay lowercase.
pub fn title_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (i, word) in text.split(' ').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let bare = word.trim_end_matches([',', '.']);
        if i > 0 && SMALL_WORDS.contains(&bare) {
            out.push_str(word);
            continue;
        }
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    out
}

/// Alert offsets as typed: lead times only, the day-of alert implied,
/// `!0` when it is off.
pub fn alert_list_text(offsets: &[String]) -> String {
    let mut items: Vec<&str> = offsets
        .iter()
        .map(String::as_str)
        .filter(|o| *o != "0")
        .collect();
    if !offsets.iter().any(|o| o == "0") {
        items.push("!0");
    }
    items.join(",")
}

/// An offset for people: "0" (the day itself) is "Due".
pub fn offset_text(offset: &str) -> &str {
    if offset == "0" { "Due" } else { offset }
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
            "How long before the date to alert, e.g. 30d,7d,1d. An alert on the day "
            "is automatic; add !0 to turn it off. Units: m (minutes), h, d, w, mo, y."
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

/// The Repeat field: free text ("2w", "3mo") with common presets.
pub fn repeat_field(value: &str, placeholder: &str) -> Markup {
    html! {
        label {
            "Repeat"
            input type="text" name="repeat" value=(value) placeholder=(placeholder)
                list="repeat-presets" autocomplete="off";
        }
        datalist #repeat-presets {
            @for (v, text) in REPEAT_PRESETS { option value=(v) { (text) } }
        }
        span.help { "Every N days, weeks, months or years: 1d, 2w, 3mo, 1y. never stops it." }
    }
}

const REPEAT_PRESETS: [(&str, &str); 6] = [
    ("never", "Never"),
    ("1d", "Every Day"),
    ("1w", "Every Week"),
    ("2w", "Every 2 Weeks"),
    ("1mo", "Every Month"),
    ("1y", "Every Year"),
];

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

/// The breakdown line ("2 Months, 17 Days"), unless it adds nothing.
pub fn breakdown(countdown: &Countdown) -> Markup {
    let text = &countdown.breakdown;
    html! {
        @if !text.is_empty() && *text != countdown.text() {
            div.breakdown { (title_case(text)) }
        }
    }
}

/// An alert's offset as a chip, styled by its status.
pub fn status_chip(alert: &AlertView) -> Markup {
    let channel = alert.channel.display_name();
    html! {
        span class={ "chip " (alert.status.as_str()) }
            title={ (title_case(&alert.label)) " · " (channel) " · " (alert.fire_at_home)
                " · " (alert.status.label()) } {
            (offset_text(&alert.offset))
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
