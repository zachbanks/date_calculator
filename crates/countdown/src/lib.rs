//! `countdown`: a self-hosted countdown server with lead-time alerts.
//!
//! [`app::App`] holds every operation. [`api`] exposes them as JSON
//! under `/api/v1` (bearer token) and [`web`] as HTML pages (no login;
//! the tailnet is the boundary). Time comes from an injected
//! [`clock::Clock`] and alerts go out through [`sender::Sender`]s, so
//! tests can control both.

pub mod api;
pub mod app;
pub mod backup;
pub mod calendar;
pub mod clock;
pub mod model;
pub mod schedule;
pub mod sender;
pub mod store;
pub mod view;
pub mod web;

use app::App;
use axum::Router;
use std::sync::Arc;

/// The whole HTTP surface.
pub fn router(app: Arc<App>) -> Router {
    Router::new()
        .merge(api::routes(app.clone()))
        .merge(web::routes(app))
}

/// Runs the scheduler until the process ends: tick, then sleep until the
/// next due time (at most an hour) or until an edit wakes it.
pub async fn run_scheduler(app: Arc<App>) {
    loop {
        let next = match app.tick().await {
            Ok(next) => next,
            Err(e) => {
                tracing::error!("scheduler tick failed: {e}");
                Some(app.now() + chrono::Duration::minutes(1))
            }
        };
        let max = std::time::Duration::from_secs(3600);
        let wait = next
            .map(|t| (t - app.now()).to_std().unwrap_or_default())
            .unwrap_or(max)
            .min(max);
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            _ = app.changed() => {}
        }
    }
}
