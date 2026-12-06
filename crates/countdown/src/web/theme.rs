//! Themes. Each one is a CSS file in `assets/themes/` that sets the
//! colour variables. `/theme.css` serves the chosen one after
//! `style.css`; System serves nothing, so the page follows the
//! system's light or dark setting.
//!
//! To add a theme: put its file in `assets/themes/` and add a row to
//! [`THEMES`].

use super::{AppState, WebError};
use crate::app::SYSTEM_THEME;
use axum::extract::{Form, State};
use axum::http::header;
use axum::response::{IntoResponse, Redirect, Response};
use maud::{Markup, html};
use serde::Deserialize;

/// One theme: id, name, CSS, and the background and accent for its swatch.
struct Theme {
    id: &'static str,
    name: &'static str,
    css: &'static str,
    swatch: (&'static str, &'static str),
}

const THEMES: [Theme; 5] = [
    Theme {
        id: SYSTEM_THEME,
        name: "System",
        css: "",
        swatch: ("#7c8186", "#e0a526"),
    },
    Theme {
        id: "light",
        name: "Light",
        css: include_str!("../../assets/themes/light.css"),
        swatch: ("#f3f4f5", "#b7800f"),
    },
    Theme {
        id: "dark",
        name: "Dark",
        css: include_str!("../../assets/themes/dark.css"),
        swatch: ("#0e1012", "#e0a526"),
    },
    Theme {
        id: "one-dark",
        name: "One Dark",
        css: include_str!("../../assets/themes/one-dark.css"),
        swatch: ("#282c34", "#61afef"),
    },
    Theme {
        id: "tokyo-night",
        name: "Tokyo Night",
        css: include_str!("../../assets/themes/tokyo-night.css"),
        swatch: ("#1a1b26", "#7aa2f7"),
    },
];

/// `GET /theme.css`: the chosen theme's colours and UI font. Never cached, so a new
/// choice shows on the next page.
pub async fn css(State(app): State<AppState>) -> Result<Response, WebError> {
    let id = app.theme()?;
    let theme = THEMES.iter().find(|t| t.id == id).map_or("", |t| t.css);
    let css = format!("{theme}{}", super::fonts::css(&app.font()?));
    let headers = [
        (header::CONTENT_TYPE, "text/css"),
        (header::CACHE_CONTROL, "no-cache"),
    ];
    Ok((headers, css).into_response())
}

#[derive(Deserialize)]
pub struct ThemeForm {
    #[serde(default)]
    theme: String,
}

/// `POST /settings/theme`.
pub async fn save(State(app): State<AppState>, Form(form): Form<ThemeForm>) -> Response {
    let ids = THEMES.map(|t| t.id);
    match app.set_theme(form.theme.trim(), &ids) {
        Ok(()) => Redirect::to("/settings#appearance").into_response(),
        Err(err) => WebError::from(err).into_response(),
    }
}

#[derive(Deserialize)]
pub struct ClockForm {
    #[serde(default)]
    hours: String,
}

/// `POST /settings/clock`: 12- or 24-hour clock banner.
pub async fn save_clock(State(app): State<AppState>, Form(form): Form<ClockForm>) -> Response {
    match app.set_clock_hours(form.hours.trim()) {
        Ok(()) => Redirect::to("/settings#appearance").into_response(),
        Err(err) => WebError::from(err).into_response(),
    }
}

/// The Appearance panel on Settings: one swatch button per theme, and
/// the font and the clock style.
pub fn section(current: &str, font: &str, twelve_hour: bool) -> Markup {
    html! {
        section.panel #appearance {
            h2 { "Appearance" }
            // Not boosted: htmx would swap only the body and keep the old
            // /theme.css in the head, so the new colours would not load.
            form.themes method="post" action="/settings/theme" hx-boost="false" {
                @for t in &THEMES {
                    button type="submit" aria-pressed=(t.id == current) name="theme" value=(t.id) {
                        span.swatch style={ "--sw-bg: " (t.swatch.0) "; --sw-accent: " (t.swatch.1) } {}
                        (t.name)
                    }
                }
            }
            p.help { "System follows your device's light or dark setting." }
            (super::fonts::field(font))
            form.clock-style method="post" action="/settings/clock" {
                span.section-label { "Clock" }
                div.segmented-buttons {
                    button type="submit" name="hours" value="12" aria-pressed=(twelve_hour) { "12 Hour" }
                    button type="submit" name="hours" value="24" aria-pressed=(!twelve_hour) { "24 Hour" }
                }
            }
        }
    }
}
