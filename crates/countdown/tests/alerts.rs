//! Alerts: fire times, channels, late/missed, retries and failures.

mod common;

use axum::http::StatusCode;
use chrono::Duration;
use common::{Harness, PUBLIC_URL, alert_statuses, pairs, utc};
use countdown::sender::SendOutcome;
use serde_json::json;

#[tokio::test]
async fn alerts_fire_at_their_times_and_the_entry_moves_to_done() {
    let h = Harness::new();
    let e = h.add("Call mom 7/10/2026 @1d,0").await;
    let id = e["id"].as_i64().unwrap();

    assert_eq!(h.tick().await, Some(utc(2026, 7, 9, 13, 0)));
    assert!(h.ha.messages().is_empty());

    assert_eq!(
        h.tick_at(utc(2026, 7, 9, 13, 0)).await,
        Some(utc(2026, 7, 10, 13, 0))
    );
    h.tick_at(utc(2026, 7, 10, 13, 0)).await;

    let messages = h.ha.messages();
    assert_eq!(h.ha.titles(), vec!["Call mom: 1 day", "Call mom is today"]);
    assert_eq!(messages[1].body, "Friday, July 10, 2026");
    assert_eq!(messages[1].open_url, format!("{PUBLIC_URL}/entries/{id}"));
    assert!(h.pushover.messages().is_empty());

    let e = h.get(&format!("/api/v1/entries/{id}")).await;
    assert_eq!(alert_statuses(&e), pairs(&[("1d", "sent"), ("0", "sent")]));
    assert_eq!(e["state"], "active");
    assert_eq!(e["countdown"]["value"], "Today");

    // The day ends at midnight New York time.
    h.tick_at(utc(2026, 7, 11, 4, 0)).await;
    let done = h.get("/api/v1/entries?state=done").await;
    assert_eq!(done[0]["id"], id);
    assert_eq!(done[0]["countdown"]["past"], true);
    assert_eq!(done[0]["countdown"]["unit"], "day ago");
    assert!(
        h.get("/api/v1/entries")
            .await
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn zoned_entries_show_home_time_first_and_alert_at_exact_offsets() {
    let h = Harness::new();
    let e = h.add("Launch stream 7/20/2026 9pm PST @1h,0").await;

    assert_eq!(e["target"]["zone"], "PST");
    assert_eq!(e["target"]["instant"], "2026-07-21T04:00:00Z");
    assert_eq!(e["target"]["when"], "Tuesday, July 21, 2026 12:00 AM EDT");
    assert_eq!(e["target"]["when_original"], "9:00 PM PDT");
    assert_eq!(e["alerts"][0]["fire_at"], "2026-07-21T03:00:00Z");
    assert_eq!(e["alerts"][1]["fire_at"], "2026-07-21T04:00:00Z");

    h.tick_at(utc(2026, 7, 21, 3, 0)).await;
    h.tick_at(utc(2026, 7, 21, 4, 0)).await;
    assert_eq!(
        h.ha.titles(),
        vec!["Launch stream: 1 hour", "Launch stream is now"]
    );
    assert_eq!(
        h.ha.messages()[0].body,
        "Tuesday, July 21, 2026 12:00 AM EDT (9:00 PM PDT)"
    );
}

#[tokio::test]
async fn after_a_restart_recent_alerts_go_out_late_and_old_ones_are_missed() {
    let mut h = Harness::new();
    let e = h.add("Pay rent 7/12/2026 @3d,1d,!0").await;
    let path = format!("/api/v1/entries/{}", e["id"]);

    // Down from now until 2 hours after the 1-day alert (26 hours after
    // the 3-day one).
    h.set_now(utc(2026, 7, 11, 15, 0));
    h.restart();
    h.tick().await;

    assert_eq!(h.ha.titles(), vec!["Pay rent: 1 day (late)"]);
    let e = h.get(&path).await;
    assert_eq!(
        alert_statuses(&e),
        pairs(&[("3d", "missed"), ("1d", "late-sent")])
    );
}

#[tokio::test]
async fn failed_sends_retry_with_backoff_for_an_hour_then_fail() {
    let h = Harness::new();
    let e = h.add("Renew permit 7/10/2026 @1d,!0").await;
    let path = format!("/api/v1/entries/{}", e["id"]);
    let fire = utc(2026, 7, 9, 13, 0);
    h.ha.queue(std::iter::repeat_n(
        SendOutcome::Retryable("HTTP 503".into()),
        20,
    ));

    let mut next = h.tick_at(fire).await;
    assert_eq!(next, Some(fire + Duration::minutes(1)));
    while let Some(t) = next.filter(|t| *t <= fire + Duration::hours(2)) {
        next = h.tick_at(t).await;
    }

    let attempts: Vec<_> = (0..h.ha.messages().len()).collect();
    assert_eq!(attempts.len(), 8, "tries at 0, 1, 3, 7, 15, 30, 45, 60 min");
    let e = h.get(&path).await;
    assert_eq!(alert_statuses(&e), pairs(&[("1d", "failed")]));
    assert_eq!(e["alerts"][0]["attempts"], 8);
    assert_eq!(e["alerts"][0]["last_error"], "HTTP 503");
}

#[tokio::test]
async fn a_permanent_failure_is_not_retried() {
    let h = Harness::new();
    let e = h.add("Renew permit 7/10/2026 @1d,!0").await;
    h.ha.queue([SendOutcome::Permanent("401 Unauthorized".into())]);
    h.tick_at(utc(2026, 7, 9, 13, 0)).await;
    h.tick_at(utc(2026, 7, 9, 15, 0)).await;
    assert_eq!(h.ha.messages().len(), 1);
    let e = h.get(&format!("/api/v1/entries/{}", e["id"])).await;
    assert_eq!(alert_statuses(&e), pairs(&[("1d", "failed")]));
}

#[tokio::test]
async fn a_retry_that_succeeds_is_sent() {
    let h = Harness::new();
    let e = h.add("Renew permit 7/10/2026 @1d,!0").await;
    h.ha.queue([SendOutcome::Retryable("timeout".into())]);
    let next = h.tick_at(utc(2026, 7, 9, 13, 0)).await.unwrap();
    h.tick_at(next).await;
    let e = h.get(&format!("/api/v1/entries/{}", e["id"])).await;
    assert_eq!(alert_statuses(&e), pairs(&[("1d", "sent")]));
    assert_eq!(h.ha.titles(), vec!["Renew permit: 1 day"; 2]);
}

#[tokio::test]
async fn a_day_of_alert_keeps_retrying_after_the_entry_is_done() {
    let h = Harness::new();
    let e = h.add("Meeting 7/9/2026 @ 3pm @0").await;
    let path = format!("/api/v1/entries/{}", e["id"]);
    h.ha.queue([SendOutcome::Retryable("HTTP 503".into())]);

    let next = h.tick_at(utc(2026, 7, 9, 19, 0)).await;
    assert_eq!(h.get(&path).await["state"], "done");
    assert_eq!(next, Some(utc(2026, 7, 9, 19, 1)));
    h.tick_at(utc(2026, 7, 9, 19, 1)).await;

    assert_eq!(h.ha.messages().len(), 2);
    assert_eq!(alert_statuses(&h.get(&path).await), pairs(&[("0", "sent")]));
}

#[tokio::test]
async fn failed_alerts_stay_visible_after_the_entry_is_done() {
    let h = Harness::new();
    let e = h.add("Meeting 7/9/2026 @ 3pm @0").await;
    let path = format!("/api/v1/entries/{}", e["id"]);
    h.ha.queue([SendOutcome::Permanent("401".into())]);
    h.tick_at(utc(2026, 7, 9, 19, 0)).await;
    let e = h.get(&path).await;
    assert_eq!(e["state"], "done");
    assert_eq!(alert_statuses(&e), pairs(&[("0", "failed")]));
}

#[tokio::test]
async fn channels_come_from_settings_template_or_entry() {
    let h = Harness::new();
    let (status, _) = h
        .patch(
            "/api/v1/settings",
            json!({ "default_channels": "ha,pushover" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    h.add("Both 7/10/2026 @0").await;
    let (_, only) = h
        .post(
            "/api/v1/entries",
            json!({ "line": "Pushover only 7/10/2026 @0", "channels": "pushover" }),
        )
        .await;
    assert_eq!(only["channels"], json!(["pushover"]));
    assert_eq!(only["overrides"]["channels"], true);

    h.tick_at(utc(2026, 7, 10, 13, 0)).await;
    assert_eq!(h.ha.titles(), vec!["Both is today"]);
    let mut po = h.pushover.titles();
    po.sort();
    assert_eq!(po, vec!["Both is today", "Pushover only is today"]);
}

#[tokio::test]
async fn event_template_sends_the_day_of_alert_at_high_priority() {
    let h = Harness::new();
    let e = h.add("Party 7/10/2026 #event").await;
    assert_eq!(e["template"], "Event");
    assert_eq!(e["color"], "#2563eb");
    // 7 days before is already past.
    assert_eq!(
        alert_statuses(&e),
        pairs(&[
            ("7d", "skipped"),
            ("1d", "pending"),
            ("2h", "pending"),
            ("0", "pending"),
        ])
    );
    for t in [
        utc(2026, 7, 9, 13, 0),
        utc(2026, 7, 10, 11, 0),
        utc(2026, 7, 10, 13, 0),
    ] {
        h.tick_at(t).await;
    }
    let sent: Vec<_> =
        h.ha.messages()
            .into_iter()
            .map(|m| (m.title, m.high_priority))
            .collect();
    assert_eq!(
        sent,
        vec![
            ("Party: 1 day".to_string(), false),
            ("Party: 2 hours".to_string(), false),
            ("Party is today".to_string(), true),
        ]
    );
}

#[tokio::test]
async fn date_only_alerts_keep_nine_am_across_daylight_saving() {
    let h = Harness::new();
    let e = h.add("Clocks 11/3/2026 @7d,0").await;
    assert_eq!(e["alerts"][0]["fire_at"], "2026-10-27T13:00:00Z");
    assert_eq!(e["alerts"][1]["fire_at"], "2026-11-03T14:00:00Z");
    assert_eq!(
        e["alerts"][0]["fire_at_home"],
        "Tuesday, October 27, 2026 9:00 AM"
    );
}

#[tokio::test]
async fn settings_change_alert_times() {
    let h = Harness::new();
    let e = h.add("Call 7/10/2026 @0").await;
    let path = format!("/api/v1/entries/{}", e["id"]);

    let (status, s) = h
        .patch("/api/v1/settings", json!({ "alert_time": "08:00" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(s["alert_time"], "08:00");
    assert_eq!(
        h.get(&path).await["alerts"][0]["fire_at"],
        "2026-07-10T12:00:00Z"
    );

    h.patch(
        "/api/v1/settings",
        json!({ "home_zone": "america/los_angeles" }),
    )
    .await;
    assert_eq!(
        h.get(&path).await["alerts"][0]["fire_at"],
        "2026-07-10T15:00:00Z"
    );
    assert_eq!(
        h.get("/api/v1/settings").await["home_zone"],
        "America/Los_Angeles"
    );

    let (status, body) = h
        .patch("/api/v1/settings", json!({ "home_zone": "Mars/Base" }))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "invalid_zone");
}
