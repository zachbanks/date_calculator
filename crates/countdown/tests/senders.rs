//! Contract tests for the real senders, against a local stub server.

mod common;

use common::stub::Stub;
use common::{Harness, PUBLIC_URL, alert_statuses, pairs, utc};
use countdown::model::Channel;
use countdown::sender::{
    HaConfig, HaSender, Message, PushoverConfig, PushoverSender, SendOutcome, Sender, Senders,
};
use serde_json::json;
use std::sync::Arc;

/// The webhook ID is the secret: anyone with it can post to the hook.
const HOOK_ID: &str = "countdown-7f3a";
const HOOK: &str = "/api/webhook/countdown-7f3a";
const PUSHOVER_TOKEN: &str = "pushover-app-token";
const PUSHOVER_USER: &str = "pushover-user-key";

fn message(high_priority: bool, extra_url: Option<&str>) -> Message {
    Message {
        title: "Dentist recall: 7 days".into(),
        body: "Wednesday, July 15, 2026".into(),
        open_url: "https://countdown.test/entries/1".into(),
        extra_url: extra_url.map(str::to_string),
        high_priority,
    }
}

fn ha(base_url: String) -> HaSender {
    HaSender::new(HaConfig {
        webhook_url: format!("{base_url}{HOOK}"),
    })
}

fn pushover(base_url: String) -> PushoverSender {
    PushoverSender::new(PushoverConfig {
        base_url,
        token: PUSHOVER_TOKEN.into(),
        user: PUSHOVER_USER.into(),
    })
}

#[tokio::test]
async fn ha_without_a_link_sends_a_null_link() {
    let stub = Stub::start().await;
    ha(stub.url()).send(&message(false, None)).await;
    let body = stub.only().json();
    assert_eq!(body["link"], serde_json::Value::Null);
    assert_eq!(body["high_priority"], false);
}

#[tokio::test]
async fn ha_server_errors_are_retried_and_auth_errors_are_not() {
    let stub = Stub::start().await;
    stub.reply(502, "Bad Gateway");
    stub.reply(401, "401: Unauthorized");
    let sender = ha(stub.url());

    let first = sender.send(&message(false, None)).await;
    let SendOutcome::Retryable(error) = first else {
        panic!("{first:?}")
    };
    assert!(error.contains("502"), "{error}");

    let second = sender.send(&message(false, None)).await;
    let SendOutcome::Permanent(error) = second else {
        panic!("{second:?}")
    };
    assert!(error.contains("401"), "{error}");
    assert!(!error.contains(HOOK_ID), "{error}");
}

#[tokio::test]
async fn an_echoed_secret_never_reaches_the_error_text() {
    // A proxy or misrouted URL may reflect the request back.
    let stub = Stub::start().await;
    stub.reply(502, &format!("upstream said: no webhook {HOOK_ID}"));
    stub.reply(
        400,
        &format!(r#"{{"errors":["bad token {PUSHOVER_TOKEN} for {PUSHOVER_USER}"],"status":0}}"#),
    );

    let first = ha(stub.url()).send(&message(false, None)).await;
    let SendOutcome::Retryable(error) = first else {
        panic!("{first:?}")
    };
    assert!(error.contains("502") && !error.contains(HOOK_ID), "{error}");

    let second = pushover(stub.url()).send(&message(false, None)).await;
    let SendOutcome::Permanent(error) = second else {
        panic!("{second:?}")
    };
    assert!(error.contains("bad token"), "{error}");
    assert!(
        !error.contains(PUSHOVER_TOKEN) && !error.contains(PUSHOVER_USER),
        "{error}"
    );
}

#[tokio::test]
async fn pushover_unreachable_is_retried() {
    let outcome = pushover("http://127.0.0.1:9".into())
        .send(&message(false, None))
        .await;
    assert!(matches!(outcome, SendOutcome::Retryable(_)), "{outcome:?}");
}

#[tokio::test]
async fn an_unreachable_server_is_retried() {
    // Nothing listens on port 9 (discard) of the loopback.
    let outcome = ha("http://127.0.0.1:9".into())
        .send(&message(false, None))
        .await;
    let SendOutcome::Retryable(error) = outcome else {
        panic!("{outcome:?}")
    };
    assert!(!error.contains(HOOK_ID), "{error}");
}

#[tokio::test]
async fn pushover_posts_the_message_with_the_entry_link() {
    let stub = Stub::start().await;
    let sender = pushover(stub.url());
    let outcome = sender
        .send(&message(true, Some("https://dentist.example/book")))
        .await;
    assert_eq!(outcome, SendOutcome::Sent);

    let req = stub.only();
    assert_eq!(req.method, "POST");
    assert_eq!(req.path, "/1/messages.json");
    let field = |name: &str| {
        req.field(name)
            .unwrap_or_else(|| panic!("no {name}: {req:?}"))
    };
    assert_eq!(field("token"), PUSHOVER_TOKEN);
    assert_eq!(field("user"), PUSHOVER_USER);
    assert_eq!(field("title"), "Dentist recall: 7 days");
    assert_eq!(
        field("message"),
        "Wednesday, July 15, 2026\nhttps://dentist.example/book"
    );
    assert_eq!(field("url"), "https://countdown.test/entries/1");
    assert_eq!(field("url_title"), "Open in Countdown");
    assert_eq!(field("priority"), "1");
}

#[tokio::test]
async fn pushover_normal_priority_is_zero() {
    let stub = Stub::start().await;
    pushover(stub.url()).send(&message(false, None)).await;
    let req = stub.only();
    assert_eq!(req.field("priority").as_deref(), Some("0"));
    assert_eq!(
        req.field("message").as_deref(),
        Some("Wednesday, July 15, 2026")
    );
}

#[tokio::test]
async fn pushover_rejections_are_permanent_and_rate_limits_retry() {
    let stub = Stub::start().await;
    stub.reply(
        400,
        r#"{"token":"invalid","errors":["application token is invalid"],"status":0}"#,
    );
    stub.reply(429, r#"{"errors":["message limit reached"],"status":0}"#);
    let sender = pushover(stub.url());

    let first = sender.send(&message(false, None)).await;
    let SendOutcome::Permanent(error) = first else {
        panic!("{first:?}")
    };
    assert!(error.contains("application token is invalid"), "{error}");
    assert!(!error.contains(PUSHOVER_TOKEN) && !error.contains(PUSHOVER_USER));

    let second = sender.send(&message(false, None)).await;
    assert!(matches!(second, SendOutcome::Retryable(_)), "{second:?}");
}

#[tokio::test]
async fn ha_posts_the_alert_to_the_webhook() {
    // Home Assistant decides who gets it: the app only hands it over.
    let stub = Stub::start().await;
    let outcome = ha(stub.url())
        .send(&message(true, Some("https://dentist.example/book")))
        .await;
    assert_eq!(outcome, SendOutcome::Sent);

    let req = stub.only();
    assert_eq!(req.method, "POST");
    assert_eq!(req.path, HOOK);
    assert_eq!(
        req.header("authorization"),
        None,
        "a webhook needs no token"
    );
    assert_eq!(
        req.json(),
        json!({
            "title": "Dentist recall: 7 days",
            "message": "Wednesday, July 15, 2026",
            "url": "https://countdown.test/entries/1",
            "link": "https://dentist.example/book",
            "high_priority": true
        })
    );
}

#[tokio::test]
async fn a_due_alert_reaches_home_assistant_end_to_end() {
    let stub = Stub::start().await;
    let mut senders = Senders::new();
    senders.insert(Channel::Ha, Arc::new(ha(stub.url())));
    let h = Harness::with_senders(senders);
    let entry = h.add("Call mom 7/10/2026 @1d").await;

    // 9:00 AM New York on Jul 9: the 1-day alert is due.
    h.tick_at(utc(2026, 7, 9, 13, 0)).await;

    let req = stub.only();
    assert_eq!(req.path, HOOK);
    assert_eq!(req.json()["title"], "Call mom: 1 day");
    let open = format!("{PUBLIC_URL}/entries/{}", entry["id"]);
    assert_eq!(req.json()["url"], open);
    let path = format!("/api/v1/entries/{}", entry["id"]);
    assert_eq!(
        alert_statuses(&h.get(&path).await),
        pairs(&[("1d", "sent"), ("0", "pending")])
    );
}
