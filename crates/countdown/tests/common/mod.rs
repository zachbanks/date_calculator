//! Shared harness: the router built in-process with a temp SQLite file, a
//! fake clock and a recording sender per channel.

#![allow(dead_code)]

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use countdown::app::{App, AppConfig};
use countdown::clock::FakeClock;
use countdown::model::Channel;
use countdown::sender::{RecordingSender, Senders};
use countdown::store::Store;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use tower::ServiceExt;

pub const TOKEN: &str = "test-token";
pub const PUBLIC_URL: &str = "https://countdown.test";

pub fn utc(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<Utc> {
    NaiveDate::from_ymd_opt(y, m, d)
        .unwrap()
        .and_hms_opt(h, min, 0)
        .unwrap()
        .and_utc()
}

pub struct Harness {
    pub app: Arc<App>,
    pub clock: Arc<FakeClock>,
    pub ha: Arc<RecordingSender>,
    pub pushover: Arc<RecordingSender>,
    dir: tempfile::TempDir,
}

impl Harness {
    /// A fresh server at Wed Jul 8 2026, 10:00 AM New York time.
    pub fn new() -> Harness {
        let dir = tempfile::tempdir().unwrap();
        let clock = Arc::new(FakeClock::new(utc(2026, 7, 8, 14, 0)));
        let (app, ha, pushover) = build(&dir.path().join("countdown.db"), clock.clone());
        Harness {
            app,
            clock,
            ha,
            pushover,
            dir,
        }
    }

    pub fn db_path(&self) -> PathBuf {
        self.dir.path().join("countdown.db")
    }

    /// Simulates a restart: a new app on the same database file, with
    /// fresh senders.
    pub fn restart(&mut self) {
        let (app, ha, pushover) = build(&self.db_path(), self.clock.clone());
        self.app = app;
        self.ha = ha;
        self.pushover = pushover;
    }

    pub fn set_now(&self, t: DateTime<Utc>) {
        self.clock.set(t);
    }

    pub fn advance(&self, by: Duration) {
        self.clock.advance(by);
    }

    pub async fn tick(&self) -> Option<DateTime<Utc>> {
        self.app.tick().await.unwrap()
    }

    /// Moves the clock to `t` and runs the scheduler.
    pub async fn tick_at(&self, t: DateTime<Utc>) -> Option<DateTime<Utc>> {
        self.set_now(t);
        self.tick().await
    }

    pub async fn call(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.call_with_token(method, path, body, Some(TOKEN)).await
    }

    pub async fn call_with_token(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
        token: Option<&str>,
    ) -> (StatusCode, Value) {
        let mut req = Request::builder().method(method).uri(path);
        if let Some(token) = token {
            req = req.header("authorization", format!("Bearer {token}"));
        }
        let req = match body {
            Some(b) => req
                .header("content-type", "application/json")
                .body(Body::from(b.to_string())),
            None => req.body(Body::empty()),
        }
        .unwrap();
        let res = countdown::router(self.app.clone())
            .oneshot(req)
            .await
            .unwrap();
        let status = res.status();
        let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        let json = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes)
                .unwrap_or(Value::String(String::from_utf8_lossy(&bytes).into_owned()))
        };
        (status, json)
    }

    pub async fn get(&self, path: &str) -> Value {
        let (status, body) = self.call(Method::GET, path, None).await;
        assert_eq!(status, StatusCode::OK, "GET {path}: {body}");
        body
    }

    pub async fn post(&self, path: &str, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, path, Some(body)).await
    }

    pub async fn patch(&self, path: &str, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, Some(body)).await
    }

    /// Creates an entry from a quick-add line; panics on failure.
    pub async fn add(&self, line: &str) -> Value {
        let (status, body) = self
            .post("/api/v1/entries", serde_json::json!({ "line": line }))
            .await;
        assert_eq!(status, StatusCode::CREATED, "add {line}: {body}");
        body
    }
}

fn build(
    path: &std::path::Path,
    clock: Arc<FakeClock>,
) -> (Arc<App>, Arc<RecordingSender>, Arc<RecordingSender>) {
    let ha = RecordingSender::new();
    let pushover = RecordingSender::new();
    let mut senders: Senders = Senders::new();
    senders.insert(Channel::Ha, ha.clone());
    senders.insert(Channel::Pushover, pushover.clone());
    let app = App::new(
        Store::open(path).unwrap(),
        clock,
        senders,
        AppConfig {
            api_token: TOKEN.into(),
            public_url: PUBLIC_URL.into(),
        },
    );
    (Arc::new(app), ha, pushover)
}

/// `(offset, status)` pairs of an entry's alerts, in fire order.
pub fn alert_statuses(entry: &Value) -> Vec<(String, String)> {
    entry["alerts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            (
                a["offset"].as_str().unwrap().to_string(),
                a["status"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

pub fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}
