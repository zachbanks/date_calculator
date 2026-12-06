//! The web UI: server-rendered pages, with htmx for the live preview,
//! the calculator and the card refresh. No login: the tailnet is the
//! access boundary. Pages call [`App`] directly; only the JSON API
//! needs the token.

mod assets;
mod calc;
mod calendar;
mod cards;
mod clock;
mod color;
mod entry;
mod fonts;
mod groups;
mod layout;
mod lists;
mod manage;
mod notify;
mod theme;

use crate::api::http_status;
use crate::app::{App, AppError, AppResult};
use axum::Router;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use maud::Markup;
use std::sync::Arc;

type AppState = Arc<App>;

/// The page routes. Merge them with [`crate::api::routes`] at the root.
pub fn routes(app: AppState) -> Router {
    Router::new()
        .route("/", get(lists::countdowns))
        .route("/cards", get(lists::card_lists))
        .route("/cards/order", post(lists::set_order))
        .route("/cards/sort", post(lists::set_sort))
        .route("/palette", get(lists::palette))
        .route("/entries", post(lists::quick_add))
        .route("/entries/{id}", get(entry::show).post(entry::update))
        .route("/entries/{id}/edit", get(entry::edit))
        .route("/entries/{id}/{action}", post(entry::set_state))
        .route("/preview", get(lists::preview))
        .route("/trash", get(lists::trash))
        .route("/groups/rename", post(groups::rename))
        .route("/groups/delete", post(groups::delete))
        .route("/trash/empty", post(lists::empty_trash))
        .route("/templates", get(manage::list).post(manage::create))
        .route("/templates/{id}", post(manage::update))
        .route("/templates/{id}/{action}", post(manage::template_action))
        .route(
            "/settings",
            get(manage::settings).post(manage::save_settings),
        )
        .route("/settings/notifications", post(notify::save))
        .route("/settings/notifications/test/{channel}", post(notify::test))
        .route("/calendar/{file}", get(calendar::feed))
        .route("/settings/calendar/reset", post(calendar::reset))
        .route("/calculator", get(calc::calculator))
        .route("/calculator/result", get(calc::result))
        .route("/assets/style.css", get(assets::style))
        .route("/assets/htmx.min.js", get(assets::htmx))
        .route("/assets/app.js", get(assets::app_js))
        .route("/assets/icon.svg", get(assets::icon))
        .route("/assets/favicon.svg", get(assets::favicon))
        .route("/assets/apple-touch-icon.png", get(assets::touch_icon))
        .route("/assets/fonts/{name}", get(assets::font))
        .route("/theme.css", get(theme::css))
        .route("/settings/theme", post(theme::save))
        .route("/settings/clock", post(theme::save_clock))
        .route("/settings/font", post(fonts::save))
        .with_state(app)
}

/// A page that failed: an error page with the message and status.
struct WebError(AppError);

impl From<AppError> for WebError {
    fn from(err: AppError) -> Self {
        WebError(err)
    }
}

impl IntoResponse for WebError {
    fn into_response(self) -> Response {
        let body = layout::page("Error", "", maud::html! { p.error { (self.0.message) } });
        (http_status(&self.0), body).into_response()
    }
}

type WebResult = Result<Markup, WebError>;

/// A form that failed: the same page again, built by `page` with the
/// error message, under the error's status.
fn rerender(err: AppError, page: impl FnOnce(&str) -> AppResult<Markup>) -> Response {
    let status: StatusCode = http_status(&err);
    match page(&err.message) {
        Ok(markup) => (status, markup).into_response(),
        Err(page_err) => WebError(page_err).into_response(),
    }
}
