//! Notification settings: Home Assistant and Pushover details entered in
//! the web Settings page, applied without a restart, never shown back.

mod common;

use axum::http::StatusCode;
use common::stub::Stub;
use common::{Harness, alert_statuses, utc};
use countdown::sender::NotifyConfig;

const HOOK_ID: &str = "countdown-settings-hook";
const PUSHOVER_TOKEN: &str = "pushover-settings-token";
const PUSHOVER_USER: &str = "pushover-settings-user";

/// The webhook URL on the stub at `base`, or blank (keep the saved one).
fn hook(base: &str) -> String {
    format!("{base}/api/webhook/{HOOK_ID}")
}

fn ha_fields(webhook: &str) -> Vec<(&str, &str)> {
    vec![
        ("ha_webhook", webhook),
        ("pushover_token", ""),
        ("pushover_user", ""),
    ]
}

/// Adds an entry due at 11 AM New York today, then runs the scheduler.
async fn send_one(h: &Harness, line: &str) -> serde_json::Value {
    let e = h.add(line).await;
    h.tick_at(utc(2026, 7, 8, 15, 0)).await;
    h.get(&format!("/api/v1/entries/{}", e["id"])).await
}

#[tokio::test]
async fn saving_home_assistant_settings_turns_the_channel_on() {
    let stub = Stub::start().await;
    let h = Harness::configured(NotifyConfig::default());
    let url = stub.url();
    let res = h
        .form("/settings/notifications", &ha_fields(&hook(&url)))
        .await;
    assert_eq!(res.status, StatusCode::SEE_OTHER, "{}", res.body);
    assert_eq!(res.location.as_deref(), Some("/settings"));

    let e = send_one(&h, "Call mom 7/8/2026 11am").await;
    assert_eq!(alert_statuses(&e)[0].1, "sent");
    let got = stub.only();
    assert_eq!(got.path, format!("/api/webhook/{HOOK_ID}"));
    assert_eq!(got.json()["title"], "Call mom is now");
}

#[tokio::test]
async fn the_settings_page_never_shows_a_saved_secret() {
    let h = Harness::configured(NotifyConfig::default());
    let hook_url = hook("http://ha.test");
    let mut fields = ha_fields(&hook_url);
    fields[1] = ("pushover_token", PUSHOVER_TOKEN);
    fields[2] = ("pushover_user", PUSHOVER_USER);
    h.form("/settings/notifications", &fields).await;
    let html = h.html("/settings").await;
    for secret in [HOOK_ID, PUSHOVER_TOKEN, PUSHOVER_USER] {
        assert!(!html.contains(secret), "{secret} leaked: {html}");
    }
}

#[tokio::test]
async fn a_blank_secret_field_keeps_the_saved_secret() {
    let stub = Stub::start().await;
    let h = Harness::configured(NotifyConfig::default());
    let url = stub.url();
    h.form("/settings/notifications", &ha_fields(&hook(&url)))
        .await;
    h.form("/settings/notifications", &ha_fields("")).await;
    send_one(&h, "Call mom 7/8/2026 11am").await;
    assert_eq!(stub.only().path, format!("/api/webhook/{HOOK_ID}"));
}

#[tokio::test]
async fn clearing_a_channel_turns_it_off() {
    let h = Harness::configured(NotifyConfig::default());
    h.form(
        "/settings/notifications",
        &ha_fields(&hook("http://ha.test")),
    )
    .await;
    let mut fields = ha_fields("");
    fields.push(("ha_clear", "on"));
    h.form("/settings/notifications", &fields).await;
    let e = send_one(&h, "Call mom 7/8/2026 11am").await;
    assert_eq!(e["alerts"][0]["status"], "failed");
    assert!(
        h.html("/settings")
            .await
            .contains("placeholder=\"Not Set\"")
    );
}

#[tokio::test]
async fn the_test_button_sends_a_test_message() {
    let stub = Stub::start().await;
    let h = Harness::configured(NotifyConfig::default());
    let url = stub.url();
    h.form("/settings/notifications", &ha_fields(&hook(&url)))
        .await;
    let res = h.form("/settings/notifications/test/ha", &[]).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    assert!(res.body.contains("Sent"), "{}", res.body);
    assert_eq!(stub.only().json()["title"], "Countdown Test");

    let res = h.form("/settings/notifications/test/pushover", &[]).await;
    assert!(res.body.contains("Not Set Up"), "{}", res.body);
}

#[tokio::test]
async fn the_test_button_uses_keys_typed_but_not_saved() {
    let stub = Stub::start().await;
    let h = Harness::configured(NotifyConfig::default());
    let url = stub.url();
    let res = h
        .form("/settings/notifications/test/ha", &ha_fields(&hook(&url)))
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    assert!(res.body.contains("Sent"), "{}", res.body);
    assert_eq!(stub.only().path, format!("/api/webhook/{HOOK_ID}"));

    // Nothing was saved: the channel is still off.
    assert!(h.html("/settings").await.contains("Not Set"));
    let res = h.form("/settings/notifications/test/ha", &[]).await;
    assert!(res.body.contains("Not Set Up"), "{}", res.body);
}

#[tokio::test]
async fn a_test_with_a_typed_key_keeps_the_other_saved_values() {
    let stub = Stub::start().await;
    let h = Harness::configured(NotifyConfig::default());
    let url = stub.url();
    h.form("/settings/notifications", &ha_fields(&hook(&url)))
        .await;
    // The webhook field is blank: the saved one is used.
    let res = h
        .form("/settings/notifications/test/ha", &ha_fields(""))
        .await;
    assert!(res.body.contains("Sent"), "{}", res.body);
    assert_eq!(stub.only().path, format!("/api/webhook/{HOOK_ID}"));
}

#[tokio::test]
async fn saved_keys_show_as_masked_ghost_text() {
    let h = Harness::configured(NotifyConfig::default());
    h.form(
        "/settings/notifications",
        &ha_fields(&hook("http://ha.test")),
    )
    .await;
    let html = h.html("/settings").await;
    assert!(
        html.contains("name=\"ha_webhook\" value=\"\" placeholder=\"••••••••\""),
        "{html}"
    );
    assert!(!html.contains("Saved. Leave blank"), "{html}");
    assert!(!html.contains(HOOK_ID));
}

#[tokio::test]
async fn server_environment_values_are_the_defaults() {
    let stub = Stub::start().await;
    let h = Harness::configured(NotifyConfig {
        ha_webhook: Some(hook(&stub.url())),
        ..NotifyConfig::default()
    });
    send_one(&h, "Call mom 7/8/2026 11am").await;
    assert_eq!(stub.only().path, format!("/api/webhook/{HOOK_ID}"));
    let html = h.html("/settings").await;
    assert!(html.contains("Set by the server environment"), "{html}");
    assert!(!html.contains(HOOK_ID));
}

#[tokio::test]
async fn the_webhook_must_be_a_web_address() {
    let h = Harness::configured(NotifyConfig::default());
    let res = h
        .form("/settings/notifications", &ha_fields("countdown-hook"))
        .await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", res.body);
    assert!(res.body.contains("http://"), "{}", res.body);
}

#[tokio::test]
async fn the_page_has_no_notify_service_or_token_fields() {
    // Home Assistant picks who is notified, in its own automation.
    let html = Harness::configured(NotifyConfig::default())
        .html("/settings")
        .await;
    for gone in [
        "ha_service",
        "ha_token",
        "ha_url\"",
        "Notify Service",
        "zach",
    ] {
        assert!(!html.contains(gone), "{gone}: {html}");
    }
    assert!(html.contains("Webhook URL"), "{html}");
}
