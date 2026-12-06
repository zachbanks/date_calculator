//! The web UI: server-rendered pages with htmx for the live preview and
//! calculator. No login: the tailnet is the access boundary. Pages call
//! [`App`] directly; only the JSON API needs the token.

mod calc;
mod cards;
mod entry;
mod layout;
mod manage;

use crate::app::{App, EntryInput};
use crate::model::EntryState;
use axum::Router;
use axum::extract::{Form, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use maud::Markup;
use serde::Deserialize;
use std::sync::Arc;

type AppState = Arc<App>;

pub fn routes(app: AppState) -> Router {
    Router::new()
        .route("/", get(countdowns))
        .route("/entries", post(quick_add))
        .route("/entries/{id}", get(entry::show).post(entry::update))
        .route("/entries/{id}/{action}", post(entry::set_state))
        .route("/preview", get(preview))
        .route("/trash", get(trash))
        .route("/templates", get(manage::list).post(manage::create))
        .route("/templates/{id}", post(manage::update))
        .route("/templates/{id}/{action}", post(manage::act))
        .route(
            "/settings",
            get(manage::settings).post(manage::save_settings),
        )
        .route("/calculator", get(calc::calculator))
        .route("/calculator/result", get(calc::result))
        .route("/assets/style.css", get(style))
        .route("/assets/htmx.min.js", get(htmx))
        .with_state(app)
}

/// A page that failed: the error text, with its status.
struct WebError(StatusCode, String);

impl From<crate::app::AppError> for WebError {
    fn from(e: crate::app::AppError) -> Self {
        WebError(e.status(), e.message)
    }
}

impl IntoResponse for WebError {
    fn into_response(self) -> Response {
        let body = layout::page("Error", "", maud::html! { p.error { (self.1) } });
        (self.0, body).into_response()
    }
}

type WebResult = Result<Markup, WebError>;

async fn countdowns(State(app): State<AppState>) -> WebResult {
    countdowns_page(&app, "", None)
}

fn countdowns_page(app: &App, line: &str, error: Option<&str>) -> WebResult {
    let active = app.entries(EntryState::Active)?;
    let done = app.entries(EntryState::Done)?;
    Ok(cards::countdowns(&active, &done, line, error))
}

#[derive(Deserialize)]
struct LineForm {
    #[serde(default)]
    line: String,
}

/// Quick add: back to the list, or the list again with the error and
/// the line as typed.
async fn quick_add(State(app): State<AppState>, Form(form): Form<LineForm>) -> Response {
    let input = EntryInput {
        line: Some(form.line.clone()),
        ..EntryInput::default()
    };
    match app.create_entry(input) {
        Ok(_) => Redirect::to("/").into_response(),
        Err(e) => {
            let WebError(status, message) = e.into();
            match countdowns_page(&app, &form.line, Some(&message)) {
                Ok(page) => (status, page).into_response(),
                Err(e) => e.into_response(),
            }
        }
    }
}

/// The live preview under the quick-add field (an htmx fragment).
async fn preview(State(app): State<AppState>, Query(form): Query<LineForm>) -> Markup {
    if form.line.trim().is_empty() {
        return maud::html! {};
    }
    match app.preview_line(&form.line) {
        Ok(p) => cards::preview(&p),
        Err(e) => layout::error_line(Some(&e.message)),
    }
}

async fn trash(State(app): State<AppState>) -> WebResult {
    let trashed = app.entries(EntryState::Trashed)?;
    let archived = app.entries(EntryState::Archived)?;
    Ok(cards::trash(&trashed, &archived))
}

async fn style() -> impl IntoResponse {
    asset("text/css", include_str!("../../assets/style.css"))
}

async fn htmx() -> impl IntoResponse {
    asset("text/javascript", include_str!("../../assets/htmx.min.js"))
}

fn asset(content_type: &'static str, body: &'static str) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        body,
    )
}
