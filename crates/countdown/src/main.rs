//! The countdown server binary.
//!
//! Configuration comes from the environment. Every secret can be given
//! directly or as `<NAME>_FILE` (a path, e.g. a Docker secret). Secrets
//! are never logged.
//!
//! - `COUNTDOWN_API_TOKEN` (required): the bearer token for `/api/v1`.
//! - `COUNTDOWN_DB`: SQLite file (default `countdown.db`).
//! - `COUNTDOWN_ADDR`: listen address (default `127.0.0.1:8787`).
//! - `COUNTDOWN_PUBLIC_URL`: base URL used in push links (default
//!   `http://<addr>`).
//! - `COUNTDOWN_HA_TOKEN`: a Home Assistant long-lived token. Enables
//!   the `ha` channel.
//! - `COUNTDOWN_HA_URL`: Home Assistant (default
//!   `http://homeassistant.internal`).
//! - `COUNTDOWN_HA_SERVICE`: the notify service (default
//!   `notify.mobile_app_zach_iphone`).
//! - `COUNTDOWN_PUSHOVER_TOKEN` and `COUNTDOWN_PUSHOVER_USER`: the
//!   Pushover app token and user key. Both enable the `pushover`
//!   channel.
//! - `RUST_LOG`: log filter (default `info`).
//!
//! `countdown backup -` writes an online copy of `COUNTDOWN_DB` to
//! stdout and exits; it needs no other settings.

use countdown::app::{App, AppConfig};
use countdown::clock::SystemClock;
use countdown::model::Channel;
use countdown::sender::{HaConfig, HaSender, PushoverConfig, PushoverSender, Senders};
use countdown::store::Store;
use std::process::ExitCode;
use std::sync::Arc;

const PUSHOVER_API: &str = "https://api.pushover.net";

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// A secret from `name`, or from the file named by `<name>_FILE`.
/// The error names the variable or path, never the value.
fn secret(name: &str) -> Result<Option<String>, String> {
    if let Some(value) = env(name) {
        return Ok(Some(value.trim().to_string()));
    }
    let Some(path) = env(&format!("{name}_FILE")) else {
        return Ok(None);
    };
    let value = std::fs::read_to_string(&path)
        .map_err(|e| format!("can't read {name}_FILE {path}: {e}"))?;
    let value = value.trim().to_string();
    if value.is_empty() {
        return Err(format!("{name}_FILE {path} is empty"));
    }
    Ok(Some(value))
}

/// A sender for each channel whose secrets are set.
fn senders() -> Result<Senders, String> {
    let mut senders = Senders::new();
    if let Some(token) = secret("COUNTDOWN_HA_TOKEN")? {
        let config = HaConfig {
            base_url: env("COUNTDOWN_HA_URL")
                .unwrap_or_else(|| "http://homeassistant.internal".into()),
            token,
            service: env("COUNTDOWN_HA_SERVICE")
                .unwrap_or_else(|| "notify.mobile_app_zach_iphone".into()),
        };
        senders.insert(Channel::Ha, Arc::new(HaSender::new(config)));
    }
    let pushover = (
        secret("COUNTDOWN_PUSHOVER_TOKEN")?,
        secret("COUNTDOWN_PUSHOVER_USER")?,
    );
    match pushover {
        (Some(token), Some(user)) => {
            let config = PushoverConfig {
                base_url: PUSHOVER_API.into(),
                token,
                user,
            };
            senders.insert(Channel::Pushover, Arc::new(PushoverSender::new(config)));
        }
        (None, None) => {}
        _ => return Err("set both COUNTDOWN_PUSHOVER_TOKEN and COUNTDOWN_PUSHOVER_USER".into()),
    }
    Ok(senders)
}

async fn run() -> Result<(), String> {
    let api_token = secret("COUNTDOWN_API_TOKEN")?
        .ok_or("set COUNTDOWN_API_TOKEN or COUNTDOWN_API_TOKEN_FILE")?;
    let addr = env("COUNTDOWN_ADDR").unwrap_or_else(|| "127.0.0.1:8787".into());
    let db_path = env("COUNTDOWN_DB").unwrap_or_else(|| "countdown.db".into());
    let public_url = env("COUNTDOWN_PUBLIC_URL")
        .unwrap_or_else(|| format!("http://{addr}"))
        .trim_end_matches('/')
        .to_string();

    let store = Store::open(std::path::Path::new(&db_path))
        .map_err(|e| format!("can't open database {db_path}: {e}"))?;
    // A channel without a sender records its due alerts as failed,
    // with a clear reason.
    let senders = senders()?;
    for channel in Channel::ALL {
        let state = if senders.contains_key(&channel) {
            "on"
        } else {
            "off (not configured)"
        };
        tracing::info!("channel {}: {state}", channel.as_str());
    }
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

/// Writes an online copy of the database to stdout.
fn backup() -> Result<(), String> {
    let db_path = env("COUNTDOWN_DB").unwrap_or_else(|| "countdown.db".into());
    countdown::backup::copy_to(
        std::path::Path::new(&db_path),
        &mut std::io::stdout().lock(),
    )
}

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.as_slice() {
        [] => run().await,
        [command, dest] if command == "backup" && dest == "-" => backup(),
        _ => Err("usage: countdown [backup -]".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("countdown: {e}");
            ExitCode::FAILURE
        }
    }
}
