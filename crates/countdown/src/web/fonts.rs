//! UI font choices. Each pairs a text font with a monospace one for
//! numbers and the clock. style.css declares every font file and uses
//! IBM Plex by default; `/theme.css` adds the chosen pair's variables.
//!
//! To add a font: put its files in `assets/fonts/`, list them in
//! `assets.rs` and style.css, and add a row to [`FONTS`].

use super::{AppState, WebError};
use crate::app::DEFAULT_FONT;
use axum::extract::{Form, State};
use axum::response::{IntoResponse, Redirect, Response};
use maud::{Markup, html};
use serde::Deserialize;

/// One choice: id, name, text font stack, monospace stack.
struct Font {
    id: &'static str,
    name: &'static str,
    sans: &'static str,
    mono: &'static str,
}

const SYSTEM_SANS: &str = "-apple-system, BlinkMacSystemFont, \"Segoe UI\", system-ui, sans-serif";
const SYSTEM_MONO: &str = "ui-monospace, \"SF Mono\", Menlo, Consolas, monospace";

const FONTS: [Font; 5] = [
    Font {
        id: DEFAULT_FONT,
        name: "IBM Plex",
        sans: "\"IBM Plex Sans\"",
        mono: "\"IBM Plex Mono\"",
    },
    Font {
        id: "system",
        name: "System",
        sans: "",
        mono: "",
    },
    Font {
        id: "inter",
        name: "Inter",
        sans: "\"Inter\"",
        mono: "\"JetBrains Mono\"",
    },
    Font {
        id: "geist",
        name: "Geist",
        sans: "\"Geist\"",
        mono: "\"Geist Mono\"",
    },
    Font {
        id: "atkinson",
        name: "Atkinson Hyperlegible",
        sans: "\"Atkinson Hyperlegible Next\"",
        mono: "\"Atkinson Hyperlegible Mono\"",
    },
];

/// A font stack: the named font, then the system fallbacks.
fn stack(first: &str, fallback: &str) -> String {
    if first.is_empty() {
        fallback.to_string()
    } else {
        format!("{first}, {fallback}")
    }
}

/// The CSS for font `id`: nothing for the default (style.css has it).
pub fn css(id: &str) -> String {
    match FONTS.iter().find(|f| f.id == id && f.id != DEFAULT_FONT) {
        Some(f) => format!(
            "\n:root {{ --sans: {}; --mono: {}; }}\n",
            stack(f.sans, SYSTEM_SANS),
            stack(f.mono, SYSTEM_MONO)
        ),
        None => String::new(),
    }
}

#[derive(Deserialize)]
pub struct FontForm {
    #[serde(default)]
    font: String,
}

/// `POST /settings/font`.
pub async fn save(State(app): State<AppState>, Form(form): Form<FontForm>) -> Response {
    let ids = FONTS.map(|f| f.id);
    match app.set_font(form.font.trim(), &ids) {
        Ok(()) => Redirect::to("/settings#appearance").into_response(),
        Err(err) => WebError::from(err).into_response(),
    }
}

/// The Font row on Settings → Appearance: each choice shown in its own
/// font, the current one pressed.
pub fn field(current: &str) -> Markup {
    html! {
        // Not boosted, like the theme: the new /theme.css must load.
        form.font-choices method="post" action="/settings/font" hx-boost="false" {
            span.section-label { "Font" }
            div.themes {
                @for f in &FONTS {
                    button type="submit" name="font" value=(f.id) aria-pressed=(f.id == current)
                        style={ "font-family: " (stack(f.sans, SYSTEM_SANS)) } {
                        (f.name)
                    }
                }
            }
        }
    }
}
