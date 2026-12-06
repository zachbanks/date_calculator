//! The calendar feed route and its part of the Settings page.

use super::{AppState, WebError};
use axum::extract::{Path, State};
use axum::http::header;
use axum::response::{IntoResponse, Redirect, Response};
use maud::{Markup, html};

/// `GET /calendar/<token>.ics`: the feed. The token is the only key,
/// so a wrong one is simply not found.
pub async fn feed(State(app): State<AppState>, Path(file): Path<String>) -> Response {
    let token = file.strip_suffix(".ics").unwrap_or("");
    match app.calendar_feed(token) {
        Ok(body) => (
            [
                (header::CONTENT_TYPE, "text/calendar; charset=utf-8"),
                (header::CACHE_CONTROL, "private, max-age=300"),
            ],
            body,
        )
            .into_response(),
        Err(err) => WebError::from(err).into_response(),
    }
}

/// Replaces the feed link.
pub async fn reset(State(app): State<AppState>) -> Response {
    match app.reset_calendar_token() {
        Ok(_) => Redirect::to("/settings#calendar").into_response(),
        Err(err) => WebError::from(err).into_response(),
    }
}

/// The Calendar section: subscribe and copy links, and a reset button.
pub fn section(public_url: &str, token: &str) -> Markup {
    let https = format!("{public_url}/calendar/{token}.ics");
    let webcal = match https.split_once("://") {
        Some((_, rest)) => format!("webcal://{rest}"),
        None => https.clone(),
    };
    html! {
        section.panel.flow #calendar {
            h2 { "Calendar" }
            p.help {
                "Subscribe in Apple Calendar, Fantastical or any app that takes "
                "a calendar URL. Countdowns show up as events and stay in sync."
            }
            div.test-row {
                a.button href=(webcal) { "Subscribe" }
                button.secondary type="button" data-copy=(https) { "Copy Link" }
            }
            input.mono type="text" readonly value=(https) aria-label="Calendar Link";
            p.help {
                "The link works only on your tailnet. Keep it private: anyone with "
                "it can read your countdowns."
            }
            form method="post" action="/settings/calendar/reset"
                data-confirm="Reset the link? Apps subscribed to the old one stop updating." {
                button.secondary.danger type="submit" { "Reset Link" }
            }
        }
    }
}
