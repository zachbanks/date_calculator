//! Entries: countdowns, edits, yearly repeat, trash and archive.

mod common;

use axum::http::{Method, StatusCode};
use common::{Harness, alert_statuses, pairs, utc};
use serde_json::json;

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
    let e = h.add("Lease end 12/1/2026 @7d,!0").await;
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
    let e = h.add("Trip 7/20/2026 @7d,1d,!0").await;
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

#[tokio::test]
async fn quick_add_reads_24_hour_times_and_short_dates() {
    let h = Harness::new();
    for (line, local) in [
        ("Standup 0900", "2026-07-08T09:00:00"),
        ("Dentist tom 9a", "2026-07-09T09:00:00"),
        ("Dinner 7p fri", "2026-07-10T19:00:00"),
        ("Deploy 12/25 2100", "2026-12-25T21:00:00"),
        ("Renew next year", "2027-07-08T00:00:00"),
    ] {
        let e = h.add(line).await;
        assert_eq!(e["target"]["local"], local, "{line}");
    }
    let (_, e) = h
        .post(
            "/api/v1/entries",
            json!({ "title": "Gym", "date": "tom 0600" }),
        )
        .await;
    assert_eq!(e["target"]["local"], "2026-07-09T06:00:00");
}
