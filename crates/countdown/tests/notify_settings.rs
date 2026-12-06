//! Notification settings: Home Assistant and Pushover details entered in
//! the web Settings page, applied without a restart, never shown back.

mod common;

use axum::http::StatusCode;
use common::stub::Stub;
use common::{Harness, alert_statuses, utc};
use countdown::sender::NotifyConfig;

const HA_TOKEN: &str = "ha-settings-token";
const PUSHOVER_TOKEN: &str = "pushover-settings-token";
const PUSHOVER_USER: &str = "pushover-settings-user";

fn ha_fields<'a>(url: &'a str, token: &'a str) -> Vec<(&'a str, &'a str)> {
    vec![
        ("ha_url", url),
        ("ha_service", "notify.mobile_app_phone"),
        ("ha_token", token),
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
        .form("/settings/notifications", &ha_fields(&url, HA_TOKEN))
        .await;
    assert_eq!(res.status, StatusCode::SEE_OTHER, "{}", res.body);
    assert_eq!(res.location.as_deref(), Some("/settings"));

    let e = send_one(&h, "Call mom 7/8/2026 11am").await;
    assert_eq!(alert_statuses(&e)[0].1, "sent");
    let got = stub.only();
    assert_eq!(got.path, "/api/services/notify/mobile_app_phone");
    assert_eq!(
        got.header("authorization"),
        Some("Bearer ha-settings-token")
    );
}

#[tokio::test]
async fn the_settings_page_never_shows_a_saved_secret() {
    let h = Harness::configured(NotifyConfig::default());
    let mut fields = ha_fields("http://ha.test", HA_TOKEN);
    fields[3] = ("pushover_token", PUSHOVER_TOKEN);
    fields[4] = ("pushover_user", PUSHOVER_USER);
    h.form("/settings/notifications", &fields).await;
    let html = h.html("/settings").await;
    for secret in [HA_TOKEN, PUSHOVER_TOKEN, PUSHOVER_USER] {
        assert!(!html.contains(secret), "{secret} leaked: {html}");
    }
    assert!(html.contains("http://ha.test"), "{html}");
    assert!(html.contains("Saved"), "shows that a token is set: {html}");
}

#[tokio::test]
async fn a_blank_secret_field_keeps_the_saved_secret() {
    let stub = Stub::start().await;
    let h = Harness::configured(NotifyConfig::default());
    let url = stub.url();
    h.form("/settings/notifications", &ha_fields(&url, HA_TOKEN))
        .await;
    h.form("/settings/notifications", &ha_fields(&url, ""))
        .await;
    send_one(&h, "Call mom 7/8/2026 11am").await;
    assert_eq!(
        stub.only().header("authorization"),
        Some("Bearer ha-settings-token")
    );
}

#[tokio::test]
async fn clearing_a_channel_turns_it_off() {
    let h = Harness::configured(NotifyConfig::default());
    h.form(
        "/settings/notifications",
        &ha_fields("http://ha.test", HA_TOKEN),
    )
    .await;
    let mut fields = ha_fields("http://ha.test", "");
    fields.push(("ha_clear", "on"));
    h.form("/settings/notifications", &fields).await;
    let e = send_one(&h, "Call mom 7/8/2026 11am").await;
    assert_eq!(e["alerts"][0]["status"], "failed");
    assert!(!h.html("/settings").await.contains("Saved"));
}

#[tokio::test]
async fn pushover_needs_both_keys() {
    let h = Harness::configured(NotifyConfig::default());
    let mut fields = ha_fields("", "");
    fields[3] = ("pushover_token", PUSHOVER_TOKEN);
    let res = h.form("/settings/notifications", &fields).await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", res.body);
    assert!(res.body.contains("both"), "{}", res.body);
    assert!(!res.body.contains(PUSHOVER_TOKEN), "{}", res.body);
}

#[tokio::test]
async fn the_test_button_sends_a_test_message() {
    let stub = Stub::start().await;
    let h = Harness::configured(NotifyConfig::default());
    let url = stub.url();
    h.form("/settings/notifications", &ha_fields(&url, HA_TOKEN))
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
        .form(
            "/settings/notifications/test/ha",
            &ha_fields(&url, HA_TOKEN),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    assert!(res.body.contains("Sent"), "{}", res.body);
    assert_eq!(
        stub.only().header("authorization"),
        Some("Bearer ha-settings-token")
    );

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
    h.form("/settings/notifications", &ha_fields(&url, HA_TOKEN))
        .await;
    // The token field is blank (saved), the URL is still filled.
    let res = h
        .form("/settings/notifications/test/ha", &ha_fields(&url, ""))
        .await;
    assert!(res.body.contains("Sent"), "{}", res.body);
    assert_eq!(
        stub.only().header("authorization"),
        Some("Bearer ha-settings-token")
    );
}

#[tokio::test]
async fn saved_keys_show_as_masked_ghost_text() {
    let h = Harness::configured(NotifyConfig::default());
    h.form(
        "/settings/notifications",
        &ha_fields("http://ha.test", HA_TOKEN),
    )
    .await;
    let html = h.html("/settings").await;
    assert!(
        html.contains("name=\"ha_token\" value=\"\" placeholder=\"••••••••\""),
        "{html}"
    );
    assert!(!html.contains("Saved. Leave blank"), "{html}");
    assert!(!html.contains(HA_TOKEN));
}

#[tokio::test]
async fn server_environment_values_are_the_defaults() {
    let stub = Stub::start().await;
    let h = Harness::configured(NotifyConfig {
        ha_url: Some(stub.url()),
        ha_token: Some(HA_TOKEN.into()),
        ..NotifyConfig::default()
    });
    send_one(&h, "Call mom 7/8/2026 11am").await;
    assert_eq!(
        stub.only().header("authorization"),
        Some("Bearer ha-settings-token")
    );
    let html = h.html("/settings").await;
    assert!(html.contains("Set by the server environment"), "{html}");
    assert!(!html.contains(HA_TOKEN));
}
