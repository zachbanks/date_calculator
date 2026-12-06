//! The countdown server through its HTTP API, with a fake clock and
//! recording senders.

mod common;

use axum::http::{Method, StatusCode};
use chrono::Duration;
use common::{Harness, PUBLIC_URL, alert_statuses, pairs, utc};
use countdown::sender::SendOutcome;
use serde_json::json;

#[tokio::test]
async fn the_api_needs_the_bearer_token() {
    let h = Harness::new();
    for token in [None, Some("wrong")] {
        let (status, body) = h
            .call_with_token(Method::GET, "/api/v1/entries", None, token)
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"]["code"], "unauthorized");
    }
}

#[tokio::test]
async fn quick_add_creates_an_entry_with_default_template_alerts() {
    let h = Harness::new();
    let e = h.add("Dentist recall 11/24/2026+90d").await;

    assert_eq!(e["title"], "Dentist recall");
    assert_eq!(e["date_text"], "11/24/2026+90d");
    assert_eq!(e["target"]["local"], "2027-02-22T00:00:00");
    assert_eq!(e["target"]["has_time"], false);
    assert_eq!(e["target"]["when"], "Monday, February 22, 2027");
    assert_eq!(e["countdown"]["value"], "229");
    assert_eq!(e["countdown"]["unit"], "days");
    assert_eq!(e["countdown"]["breakdown"], "7 months, 14 days");
    assert_eq!(e["template"], "Default");
    assert_eq!(e["web_url"], format!("{PUBLIC_URL}/entries/{}", e["id"]));
    assert_eq!(
        alert_statuses(&e),
        pairs(&[
            ("30d", "pending"),
            ("7d", "pending"),
            ("1d", "pending"),
            ("0", "pending"),
        ])
    );
    // 30 days before, at 9:00 AM EST.
    assert_eq!(e["alerts"][0]["fire_at"], "2027-01-23T14:00:00Z");

    let list = h.get("/api/v1/entries").await;
    assert_eq!(list.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn quick_add_errors_have_stable_codes() {
    let h = Harness::new();
    for (line, code) in [
        ("11/24/2026", "missing_title"),
        ("Dentist someday", "invalid_date"),
        ("Thing 12/1 @5x", "invalid_offsets"),
        ("Launch 9pm XST", "invalid_date"),
        ("Party 12/1 PST", "invalid_date"),
        ("Thing 12/1 #nope", "unknown_template"),
    ] {
        let (status, body) = h.post("/api/v1/entries", json!({ "line": line })).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{line}: {body}");
        assert_eq!(body["error"]["code"], code, "{line}: {body}");
        assert!(body["error"]["message"].as_str().unwrap().len() > 5);
    }
    let (status, body) = h.call(Method::GET, "/api/v1/entries/999", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");
}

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
async fn timed_entries_count_down_in_hours_under_two_days() {
    let h = Harness::new();
    let e = h.add("Flight 7/9/2026 @ 6pm").await;
    // 10:00 AM Jul 8 to 6:00 PM Jul 9 is 32 hours.
    assert_eq!(e["countdown"]["value"], "32h 0m");
    assert_eq!(e["countdown"]["unit"], "left");
}

#[tokio::test]
async fn editing_the_date_recomputes_pending_alerts_and_skips_past_ones() {
    let h = Harness::new();
    let e = h.add("Lease end 12/1/2026 @7d").await;
    let path = format!("/api/v1/entries/{}", e["id"]);

    let (status, e) = h.patch(&path, json!({ "date": "12/10/2026" })).await;
    assert_eq!(status, StatusCode::OK, "{e}");
    assert_eq!(e["alerts"][0]["fire_at"], "2026-12-03T14:00:00Z");
    assert_eq!(alert_statuses(&e), pairs(&[("7d", "pending")]));

    // Seven days before Jul 12 is already past: skipped, not fired.
    let (_, e) = h.patch(&path, json!({ "date": "7/12/2026" })).await;
    assert_eq!(alert_statuses(&e), pairs(&[("7d", "skipped")]));
    h.tick().await;
    assert!(h.ha.messages().is_empty());
}

#[tokio::test]
async fn sent_alerts_stay_sent_after_an_edit() {
    let h = Harness::new();
    let e = h.add("Trip 7/20/2026 @7d,1d").await;
    let path = format!("/api/v1/entries/{}", e["id"]);
    h.tick_at(utc(2026, 7, 13, 13, 0)).await;
    assert_eq!(h.ha.titles(), vec!["Trip: 7 days"]);

    let (_, e) = h.patch(&path, json!({ "date": "7/25/2026" })).await;
    assert_eq!(
        alert_statuses(&e),
        pairs(&[("7d", "sent"), ("7d", "pending"), ("1d", "pending")])
    );

    // A new date whose 7-day alert is already past keeps the sent one
    // and adds no skipped duplicate.
    let (_, e) = h.patch(&path, json!({ "date": "7/15/2026" })).await;
    assert_eq!(
        alert_statuses(&e),
        pairs(&[("7d", "sent"), ("1d", "pending")])
    );
}

#[tokio::test]
async fn unrelated_edits_leave_alerts_alone() {
    let h = Harness::new();
    let e = h.add("Trip 7/20/2026 @7d").await;
    let path = format!("/api/v1/entries/{}", e["id"]);
    let before = e["alerts"].clone();
    let (_, e) = h
        .patch(
            &path,
            json!({ "note": "Bring passport", "title": "Big trip" }),
        )
        .await;
    assert_eq!(e["alerts"], before);
    assert_eq!(e["note"], "Bring passport");
    assert_eq!(e["title"], "Big trip");
}

#[tokio::test]
async fn yearly_entries_roll_to_the_next_occurrence_with_fresh_alerts() {
    let h = Harness::new();
    let (status, e) = h
        .post(
            "/api/v1/entries",
            json!({ "line": "Mom birthday 7/10/2026 @0", "repeats_yearly": true }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{e}");
    let path = format!("/api/v1/entries/{}", e["id"]);

    h.tick_at(utc(2026, 7, 10, 13, 0)).await;
    assert_eq!(h.ha.titles(), vec!["Mom birthday is today"]);

    h.tick_at(utc(2026, 7, 11, 4, 0)).await;
    let e = h.get(&path).await;
    assert_eq!(e["state"], "active");
    assert_eq!(e["occurrence"], 1);
    assert_eq!(e["target"]["local"], "2027-07-10T00:00:00");
    assert_eq!(alert_statuses(&e), pairs(&[("0", "pending")]));
    assert_eq!(e["countdown"]["value"], "364");

    h.tick_at(utc(2027, 7, 10, 13, 0)).await;
    assert_eq!(h.ha.titles().len(), 2);
}

#[tokio::test]
async fn a_yearly_entry_added_after_its_date_starts_at_next_year() {
    let h = Harness::new();
    let (_, e) = h
        .post(
            "/api/v1/entries",
            json!({ "line": "Anniversary 3/14/2026", "repeats_yearly": true }),
        )
        .await;
    assert_eq!(e["state"], "active");
    assert_eq!(e["target"]["local"], "2027-03-14T00:00:00");
}

#[tokio::test]
async fn after_a_restart_recent_alerts_go_out_late_and_old_ones_are_missed() {
    let mut h = Harness::new();
    let e = h.add("Pay rent 7/12/2026 @3d,1d").await;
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
    let e = h.add("Renew permit 7/10/2026 @1d").await;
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
    let e = h.add("Renew permit 7/10/2026 @1d").await;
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
    let e = h.add("Renew permit 7/10/2026 @1d").await;
    h.ha.queue([SendOutcome::Retryable("timeout".into())]);
    let next = h.tick_at(utc(2026, 7, 9, 13, 0)).await.unwrap();
    h.tick_at(next).await;
    let e = h.get(&format!("/api/v1/entries/{}", e["id"])).await;
    assert_eq!(alert_statuses(&e), pairs(&[("1d", "sent")]));
    assert_eq!(h.ha.titles(), vec!["Renew permit: 1 day"; 2]);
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
async fn templates_can_be_created_made_default_edited_and_deleted() {
    let h = Harness::new();
    let names: Vec<_> = h
        .get("/api/v1/templates")
        .await
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(names, vec!["Default", "Event", "Renewal"]);

    let (status, lease) = h
        .post(
            "/api/v1/templates",
            json!({ "name": "Lease", "offsets": "30d,60d" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{lease}");
    assert_eq!(lease["offsets"], json!(["60d", "30d"]));
    let lease_path = format!("/api/v1/templates/{}", lease["id"]);

    let apt = h.add("Apt lease 12/31/2026 #lease").await;
    assert_eq!(apt["template"], "Lease");

    let (status, _) = h.post(&format!("{lease_path}/default"), json!({})).await;
    assert_eq!(status, StatusCode::OK);
    let gym = h.add("Gym 12/31/2026").await;
    assert_eq!(gym["template"], "Lease");

    // Editing the template re-computes its entries' alerts.
    let (status, _) = h.patch(&lease_path, json!({ "offsets": "14d" })).await;
    assert_eq!(status, StatusCode::OK);
    let apt = h.get(&format!("/api/v1/entries/{}", apt["id"])).await;
    assert_eq!(alert_statuses(&apt), pairs(&[("14d", "pending")]));

    let (status, body) = h.call(Method::DELETE, &lease_path, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let (status, body) = h
        .post(
            "/api/v1/templates",
            json!({ "name": "default", "offsets": "1d" }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    // Deleting a non-default template: its entries fall back.
    let renewal = h.add("Passport 3/1/2027 #renewal").await;
    let renewal_id = h
        .get("/api/v1/templates")
        .await
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "Renewal")
        .unwrap()["id"]
        .clone();
    let (status, _) = h
        .call(
            Method::DELETE,
            &format!("/api/v1/templates/{renewal_id}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let renewal = h.get(&format!("/api/v1/entries/{}", renewal["id"])).await;
    assert_eq!(renewal["template"], json!(null));
    assert_eq!(renewal["offsets"], json!(["30d", "7d", "1d", "0"]));
}

#[tokio::test]
async fn trash_restore_archive_and_purge() {
    let h = Harness::new();
    let e = h.add("Old thing 12/1/2026").await;
    let path = format!("/api/v1/entries/{}", e["id"]);

    let (status, e) = h.call(Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(e["state"], "trashed");
    assert!(
        h.get("/api/v1/entries")
            .await
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        h.get("/api/v1/entries?state=trashed").await[0]["id"],
        e["id"]
    );

    let (_, e) = h.post(&format!("{path}/restore"), json!({})).await;
    assert_eq!(e["state"], "active");
    assert_eq!(alert_statuses(&e).len(), 4);

    let (_, e) = h.post(&format!("{path}/archive"), json!({})).await;
    assert_eq!(e["state"], "archived");

    h.call(Method::DELETE, &path, None).await;
    h.tick_at(utc(2026, 8, 6, 14, 0)).await;
    assert_eq!(h.get(&path).await["state"], "trashed");
    h.tick_at(utc(2026, 8, 7, 14, 0)).await;
    let (status, _) = h.call(Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn trashed_entries_send_nothing() {
    let h = Harness::new();
    let e = h.add("Call 7/10/2026 @0").await;
    h.call(
        Method::DELETE,
        &format!("/api/v1/entries/{}", e["id"]),
        None,
    )
    .await;
    h.tick_at(utc(2026, 7, 10, 13, 0)).await;
    assert!(h.ha.messages().is_empty());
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

#[tokio::test]
async fn parse_previews_a_line_without_saving_it() {
    let h = Harness::new();
    let (status, p) = h
        .post(
            "/api/v1/parse",
            json!({ "line": "Dentist recall 11/24/2026+90d @30d" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{p}");
    assert_eq!(p["kind"], "entry");
    assert_eq!(p["title"], "Dentist recall");
    assert_eq!(p["target"]["when"], "Monday, February 22, 2027");
    assert_eq!(
        p["alerts"][0]["fire_at_home"],
        "Saturday, January 23, 2027 9:00 AM"
    );
    assert!(
        h.get("/api/v1/entries")
            .await
            .as_array()
            .unwrap()
            .is_empty()
    );

    let (status, p) = h.post("/api/v1/parse", json!({ "line": "Dentist" })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(p["error"]["code"], "invalid_date");
}

#[tokio::test]
async fn parse_calculates_like_dcalc() {
    let h = Harness::new();
    let (_, p) = h
        .post("/api/v1/parse", json!({ "start": "yd", "end": "+10w" }))
        .await;
    assert_eq!(p["kind"], "calc");
    assert_eq!(
        p["lines"],
        json!([
            "Start: Tuesday, July 07, 2026",
            "End:   Wednesday, September 16, 2026",
            "Wed, Sept 16, 2026 :: 2 months, 9 days (71 total days)",
        ])
    );

    let (_, p) = h
        .post("/api/v1/parse", json!({ "expr": "9pm PST in UTC" }))
        .await;
    assert_eq!(
        p["lines"],
        json!([
            "From: Wednesday, July 08, 2026 21:00 PDT",
            "To:   Thursday, July 09, 2026 04:00 UTC",
        ])
    );

    let (_, p) = h
        .post(
            "/api/v1/parse",
            json!({ "end": "9pm PST", "in": "Asia/Tokyo", "clock": "12h" }),
        )
        .await;
    assert_eq!(p["lines"][1], "To:   Thursday, July 09, 2026 1:00 PM JST");

    let (status, p) = h.post("/api/v1/parse", json!({ "end": "blah" })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(p["error"]["code"], "invalid_date");
}

#[tokio::test]
async fn structured_create_and_field_validation() {
    let h = Harness::new();
    let (status, e) = h
        .post(
            "/api/v1/entries",
            json!({
                "title": "Car registration",
                "date": "3/31/2027",
                "note": "Bring insurance card",
                "urls": ["https://bmv.ohio.gov"],
                "color": "#16A34A",
                "offsets": "1mo,0",
                "priority": "high"
            }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{e}");
    assert_eq!(e["color"], "#16a34a");
    assert_eq!(e["urls"], json!(["https://bmv.ohio.gov"]));
    assert_eq!(e["priority"], "high");
    // One month before Mar 31 is Feb 28.
    assert_eq!(e["alerts"][0]["fire_at"], "2027-02-28T14:00:00Z");

    let path = format!("/api/v1/entries/{}", e["id"]);
    let (_, e) = h
        .patch(&path, json!({ "offsets": null, "color": null }))
        .await;
    assert_eq!(e["offsets"], json!(["30d", "7d", "1d", "0"]));
    assert_eq!(e["color"], json!(null));

    for (body, code) in [
        (json!({ "urls": ["javascript:alert(1)"] }), "invalid_url"),
        (json!({ "color": "red" }), "invalid_input"),
        (json!({ "channels": "email" }), "invalid_channel"),
        (json!({ "title": "  " }), "missing_title"),
        (json!({ "bogus": 1 }), "invalid_json"),
    ] {
        let (status, err) = h.patch(&path, body.clone()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(err["error"]["code"], code, "{body}: {err}");
    }
}

#[tokio::test]
async fn a_done_entry_given_a_future_date_counts_down_again() {
    let h = Harness::new();
    let e = h.add("Inspection 7/9/2026").await;
    let path = format!("/api/v1/entries/{}", e["id"]);
    h.tick_at(utc(2026, 7, 10, 4, 0)).await;
    assert_eq!(h.get(&path).await["state"], "done");

    let (_, e) = h.patch(&path, json!({ "date": "8/1/2026" })).await;
    assert_eq!(e["state"], "active");
    assert_eq!(e["countdown"]["value"], "22");
}
