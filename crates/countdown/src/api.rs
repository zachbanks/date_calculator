//! The JSON API under `/api/v1`. Every request needs
//! `Authorization: Bearer <token>`. Errors are
//! `{"error": {"code": "...", "message": "..."}}`.

use crate::app::{App, AppError, EntryInput, ParseInput, SettingsInput, TemplateInput};
use crate::model::EntryState;
use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRequest, Path, Query, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

type AppState = Arc<App>;

pub fn routes(app: AppState) -> Router {
    let api = Router::new()
        .route("/entries", get(list_entries).post(create_entry))
        .route(
            "/entries/{id}",
            get(get_entry).patch(update_entry).delete(trash_entry),
        )
        .route("/entries/{id}/restore", post(restore_entry))
        .route("/entries/{id}/archive", post(archive_entry))
        .route("/templates", get(list_templates).post(create_template))
        .route(
            "/templates/{id}",
            get(get_template)
                .patch(update_template)
                .delete(delete_template),
        )
        .route("/templates/{id}/default", post(set_default_template))
        .route("/parse", post(parse))
        .route("/settings", get(get_settings).patch(update_settings))
        .fallback(|| async { ApiError(AppError::not_found("endpoint")) })
        .layer(middleware::from_fn_with_state(app.clone(), require_token))
        .with_state(app);
    Router::new().nest("/api/v1", api)
}

/// An [`AppError`] as an HTTP response.
pub struct ApiError(pub AppError);

impl From<AppError> for ApiError {
    fn from(e: AppError) -> Self {
        ApiError(e)
    }
}

#[derive(Serialize)]
struct ErrorBody<'a> {
    error: &'a AppError,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = http_status(&self.0);
        (status, Json(ErrorBody { error: &self.0 })).into_response()
    }
}

/// The HTTP status for an app error, shared by the API and the pages.
pub(crate) fn http_status(err: &AppError) -> StatusCode {
    match err.code {
        "not_found" => StatusCode::NOT_FOUND,
        "unauthorized" => StatusCode::UNAUTHORIZED,
        "conflict" => StatusCode::CONFLICT,
        "internal" => StatusCode::INTERNAL_SERVER_ERROR,
        _ => StatusCode::UNPROCESSABLE_ENTITY,
    }
}

type ApiResult<T> = Result<Json<T>, ApiError>;

/// `Json<T>`, but a bad body becomes a JSON error with code
/// `invalid_json`.
pub struct Body<T>(pub T);

impl<S, T> FromRequest<S> for Body<T>
where
    Json<T>: FromRequest<S, Rejection = JsonRejection>,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        Json::<T>::from_request(req, state)
            .await
            .map(|Json(v)| Body(v))
            .map_err(|e| ApiError(AppError::new("invalid_json", e.body_text())))
    }
}

/// Constant-time compare, so the token can't be guessed byte by byte.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

async fn require_token(State(app): State<AppState>, req: Request, next: Next) -> Response {
    let token = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "));
    let expected = app.config.api_token.as_bytes();
    match token {
        Some(t) if !expected.is_empty() && same(t.as_bytes(), expected) => next.run(req).await,
        _ => ApiError(AppError::new(
            "unauthorized",
            "missing or wrong API token (send Authorization: Bearer <token>)",
        ))
        .into_response(),
    }
}

#[derive(Deserialize)]
struct ListQuery {
    state: Option<String>,
}

async fn list_entries(
    State(app): State<AppState>,
    Query(q): Query<ListQuery>,
) -> ApiResult<Vec<crate::view::EntryView>> {
    let state = match q.state.as_deref() {
        None => EntryState::Active,
        Some(s) => s
            .parse()
            .map_err(|m: String| AppError::new("invalid_input", m))?,
    };
    Ok(Json(app.entries(state)?))
}

async fn create_entry(
    State(app): State<AppState>,
    Body(input): Body<EntryInput>,
) -> Result<(StatusCode, Json<crate::view::EntryView>), ApiError> {
    Ok((StatusCode::CREATED, Json(app.create_entry(input)?)))
}

async fn get_entry(
    State(app): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<crate::view::EntryView> {
    Ok(Json(app.entry(id)?))
}

async fn update_entry(
    State(app): State<AppState>,
    Path(id): Path<i64>,
    Body(input): Body<EntryInput>,
) -> ApiResult<crate::view::EntryView> {
    Ok(Json(app.update_entry(id, input)?))
}

async fn trash_entry(
    State(app): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<crate::view::EntryView> {
    Ok(Json(app.trash_entry(id)?))
}

async fn restore_entry(
    State(app): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<crate::view::EntryView> {
    Ok(Json(app.restore_entry(id)?))
}

async fn archive_entry(
    State(app): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<crate::view::EntryView> {
    Ok(Json(app.archive_entry(id)?))
}

async fn list_templates(State(app): State<AppState>) -> ApiResult<Vec<crate::app::TemplateView>> {
    Ok(Json(app.templates()?))
}

async fn get_template(
    State(app): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<crate::app::TemplateView> {
    Ok(Json(app.template(id)?))
}

async fn create_template(
    State(app): State<AppState>,
    Body(input): Body<TemplateInput>,
) -> Result<(StatusCode, Json<crate::app::TemplateView>), ApiError> {
    Ok((StatusCode::CREATED, Json(app.create_template(input)?)))
}

async fn update_template(
    State(app): State<AppState>,
    Path(id): Path<i64>,
    Body(input): Body<TemplateInput>,
) -> ApiResult<crate::app::TemplateView> {
    Ok(Json(app.update_template(id, input)?))
}

async fn delete_template(
    State(app): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    app.delete_template(id)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn set_default_template(
    State(app): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<crate::app::TemplateView> {
    Ok(Json(app.set_default_template(id)?))
}

async fn parse(
    State(app): State<AppState>,
    Body(input): Body<ParseInput>,
) -> ApiResult<crate::app::ParseResult> {
    Ok(Json(app.parse(input)?))
}

async fn get_settings(State(app): State<AppState>) -> ApiResult<crate::app::SettingsView> {
    Ok(Json(app.settings_view()?))
}

async fn update_settings(
    State(app): State<AppState>,
    Body(input): Body<SettingsInput>,
) -> ApiResult<crate::app::SettingsView> {
    Ok(Json(app.update_settings(input)?))
}
