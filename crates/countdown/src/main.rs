//! The countdown server binary.
//!
//! Configuration comes from the environment:
//!
//! - `COUNTDOWN_API_TOKEN` or `COUNTDOWN_API_TOKEN_FILE` (required): the
//!   bearer token for `/api/v1`. Never logged.
//! - `COUNTDOWN_DB`: SQLite file (default `countdown.db`).
//! - `COUNTDOWN_ADDR`: listen address (default `127.0.0.1:8787`).
//! - `COUNTDOWN_PUBLIC_URL`: base URL used in push links (default
//!   `http://<addr>`).
//! - `RUST_LOG`: log filter (default `info`).

use countdown::app::{App, AppConfig};
use countdown::clock::SystemClock;
use countdown::sender::Senders;
use countdown::store::Store;
use std::process::ExitCode;
use std::sync::Arc;

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

fn api_token() -> Result<String, String> {
    if let Some(token) = env("COUNTDOWN_API_TOKEN") {
        return Ok(token.trim().to_string());
    }
    let Some(path) = env("COUNTDOWN_API_TOKEN_FILE") else {
        return Err("set COUNTDOWN_API_TOKEN or COUNTDOWN_API_TOKEN_FILE".into());
    };
    let token = std::fs::read_to_string(&path)
        .map_err(|e| format!("can't read COUNTDOWN_API_TOKEN_FILE {path}: {e}"))?;
    let token = token.trim().to_string();
    if token.is_empty() {
        return Err(format!("COUNTDOWN_API_TOKEN_FILE {path} is empty"));
    }
    Ok(token)
}

async fn run() -> Result<(), String> {
    let api_token = api_token()?;
    let addr = env("COUNTDOWN_ADDR").unwrap_or_else(|| "127.0.0.1:8787".into());
    let db_path = env("COUNTDOWN_DB").unwrap_or_else(|| "countdown.db".into());
    let public_url = env("COUNTDOWN_PUBLIC_URL")
        .unwrap_or_else(|| format!("http://{addr}"))
        .trim_end_matches('/')
        .to_string();

    let store = Store::open(std::path::Path::new(&db_path))
        .map_err(|e| format!("can't open database {db_path}: {e}"))?;
    // Push senders are added with their channels; with none configured,
    // due alerts are recorded as failed with a clear reason.
    let senders = Senders::new();
    let app = Arc::new(App::new(
        store,
        Arc::new(SystemClock),
        senders,
        AppConfig {
            api_token,
            public_url,
        },
    ));

    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .map_err(|e| format!("can't listen on {addr}: {e}"))?;
    tracing::info!("countdown listening on {addr}, database {db_path}");

    tokio::spawn(countdown::run_scheduler(app.clone()));
    axum::serve(listener, countdown::router(app))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .map_err(|e| format!("server error: {e}"))
}

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("countdown: {e}");
            ExitCode::FAILURE
        }
    }
}
