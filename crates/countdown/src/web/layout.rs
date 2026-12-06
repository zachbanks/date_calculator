//! The page shell: head, tabs and the shared bits every page uses.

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
        @if let Some(e) = error { p.error role="alert" { (e) } }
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
