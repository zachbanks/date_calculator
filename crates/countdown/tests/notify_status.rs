//! Channel status chips on Settings: green when the last send worked,
//! yellow when set up but untested, red when failing or not set up.
//! And the Settings forms save on change, with no Save buttons.

mod common;

use common::stub::Stub;
use common::{Harness, utc};
use countdown::sender::NotifyConfig;

fn hook(base: &str) -> String {
    format!("{base}/api/webhook/countdown-status")
}

/// The chip for `channel` on the Settings page: its class and text.
fn chip(html: &str, channel: &str) -> String {
    let start = html
        .find(&format!("id=\"status-{channel}\""))
        .unwrap_or_else(|| panic!("no {channel} chip: {html}"));
    let rest = &html[start..];
    rest[..rest.find("</span>").unwrap()].to_string()
}

#[tokio::test]
async fn a_channel_with_no_keys_is_red() {
    let h = Harness::configured(NotifyConfig::default());
    let html = h.html("/settings").await;
    for channel in ["ha", "pushover"] {
        let c = chip(&html, channel);
        assert!(c.contains("failing") && c.ends_with(">Off"), "{c}");
    }
}

#[tokio::test]
async fn new_keys_are_yellow_until_a_send_works_then_green() {
    let stub = Stub::start().await;
    let h = Harness::configured(NotifyConfig::default());
    let url = stub.url();
    h.form(
        "/settings/notifications",
        &[("ha_webhook", hook(&url).as_str())],
    )
    .await;
    let c = chip(&h.html("/settings").await, "ha");
    assert!(c.contains("untested") && c.ends_with(">Untested"), "{c}");

    let res = h.form("/settings/notifications/test/ha", &[]).await;
    assert!(
        res.body.contains("id=\"status-ha\""),
        "the test updates the chip: {}",
        res.body
    );
    assert!(res.body.contains("hx-swap-oob"), "{}", res.body);
    let c = chip(&h.html("/settings").await, "ha");
    assert!(c.contains("working") && c.contains("Working"), "{c}");

    // Changing the keys makes it untested again.
    h.form(
        "/settings/notifications",
        &[("ha_webhook", format!("{url}/api/webhook/other").as_str())],
    )
    .await;
    let c = chip(&h.html("/settings").await, "ha");
    assert!(c.ends_with(">Untested"), "{c}");
}

#[tokio::test]
async fn a_failed_alert_turns_the_chip_red_with_the_error() {
    let stub = Stub::start().await;
    stub.reply(401, "nope");
    let h = Harness::configured(NotifyConfig::default());
    let url = stub.url();
    h.form(
        "/settings/notifications",
        &[("ha_webhook", hook(&url).as_str())],
    )
    .await;
    h.patch(
        "/api/v1/settings",
        serde_json::json!({ "default_channels": "ha" }),
    )
    .await;
    h.add("Call mom 7/8/2026 11am").await;
    h.tick_at(utc(2026, 7, 8, 15, 0)).await;

    let c = chip(&h.html("/settings").await, "ha");
    assert!(c.contains("failing") && c.contains("Failing"), "{c}");
    assert!(c.contains("401"), "the error is in the tooltip: {c}");
}

#[tokio::test]
async fn half_a_pushover_pair_saves_without_an_error() {
    // Autosave sends one field at a time.
    let h = Harness::configured(NotifyConfig::default());
    let res = h
        .form("/settings/notifications", &[("pushover_token", "po-token")])
        .await;
    assert_eq!(res.location.as_deref(), Some("/settings"), "{}", res.body);
    let html = h.html("/settings").await;
    assert!(!html.contains("po-token"), "a saved key is never shown");
    let c = chip(&html, "pushover");
    assert!(c.ends_with(">Off"), "{c}");
}

#[tokio::test]
async fn settings_save_on_change_with_no_save_buttons() {
    let h = Harness::new();
    let html = h.html("/settings").await;
    assert!(
        !html.contains(">Save<") && !html.contains("Save Notifications"),
        "{html}"
    );
    for action in ["/settings", "/settings/notifications"] {
        let form = format!("hx-post=\"{action}\" hx-trigger=\"change\"");
        assert!(html.contains(&form), "{action} autosaves: {html}");
    }
    // htmx swaps a 422 page in, so an autosave error shows.
    let config = &html[html.find("name=\"htmx-config\"").expect("htmx config")..];
    assert!(
        config[..config.find('>').unwrap()].contains("422"),
        "{html}"
    );
}

#[tokio::test]
async fn send_test_does_not_inherit_the_autosave_select() {
    // The form selects #notifications from its reply; the test reply has
    // none, so an inherited select would blank the result line.
    let html = Harness::new().html("/settings").await;
    let button = &html[html
        .find("hx-post=\"/settings/notifications/test/ha\"")
        .unwrap()..];
    assert!(
        button[..button.find('>').unwrap()].contains("hx-select=\"unset\""),
        "{button}"
    );
}
