//! Shared harness: the router built in-process with a temp SQLite file, a
//! fake clock and a recording sender per channel.

#![allow(dead_code)]

pub mod stub;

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

    /// Like [`Harness::new`], but alerts go to `senders` (real senders
    /// aimed at a stub). The recording senders stay empty.
    pub fn with_senders(senders: Senders) -> Harness {
        let mut harness = Harness::new();
        harness.app = build_app(&harness.db_path(), harness.clock.clone(), senders);
        harness
    }

    /// Like [`Harness::new`], but with the real senders, built from the
    /// saved notification settings over the `env` defaults.
    pub fn configured(env: countdown::sender::NotifyConfig) -> Harness {
        let mut harness = Harness::new();
        let app = App::new(
            Store::open(&harness.db_path()).unwrap(),
            harness.clock.clone(),
            Senders::new(),
            AppConfig {
                api_token: TOKEN.into(),
                public_url: PUBLIC_URL.into(),
            },
        );
        harness.app = Arc::new(app.with_configured_senders(env).unwrap());
        harness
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

    /// A web page (no token): its status and HTML.
    pub async fn page(&self, path: &str) -> (StatusCode, String) {
        let req = Request::builder().uri(path).body(Body::empty()).unwrap();
        let page = self.send(req).await;
        (page.status, page.body)
    }

    /// A web page that must load.
    pub async fn html(&self, path: &str) -> String {
        let (status, body) = self.page(path).await;
        assert_eq!(status, StatusCode::OK, "GET {path}: {body}");
        body
    }

    /// Submits an HTML form (no token), as a browser does.
    pub async fn form(&self, path: &str, fields: &[(&str, &str)]) -> WebResponse {
        let body = fields
            .iter()
            .map(|(k, v)| format!("{}={}", encode(k), encode(v)))
            .collect::<Vec<_>>()
            .join("&");
        let req = Request::builder()
            .method(Method::POST)
            .uri(path)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(Body::from(body))
            .unwrap();
        self.send(req).await
    }

    async fn send(&self, req: Request<Body>) -> WebResponse {
        let res = countdown::router(self.app.clone())
            .oneshot(req)
            .await
            .unwrap();
        let status = res.status();
        let location = res
            .headers()
            .get("location")
            .map(|v| v.to_str().unwrap().to_string());
        let content_type = res
            .headers()
            .get("content-type")
            .map(|v| v.to_str().unwrap().to_string());
        let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        WebResponse {
            status,
            location,
            content_type,
            body: String::from_utf8_lossy(&bytes).into_owned(),
        }
    }

    /// Any GET (no token), for assets: status and content type included.
    pub async fn get_raw(&self, path: &str) -> WebResponse {
        let req = Request::builder().uri(path).body(Body::empty()).unwrap();
        self.send(req).await
    }
}

/// A web response: status, redirect target, content type and body.
#[derive(Debug)]
pub struct WebResponse {
    pub status: StatusCode,
    pub location: Option<String>,
    pub content_type: Option<String>,
    pub body: String,
}

/// Percent-encodes a form value.
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            b' ' => "+".to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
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
    (build_app(path, clock, senders), ha, pushover)
}

fn build_app(path: &std::path::Path, clock: Arc<FakeClock>, senders: Senders) -> Arc<App> {
    let app = App::new(
        Store::open(path).unwrap(),
        clock,
        senders,
        AppConfig {
            api_token: TOKEN.into(),
            public_url: PUBLIC_URL.into(),
        },
    );
    Arc::new(app)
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
