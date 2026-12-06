//! The subscribable calendar: an iCalendar feed of the countdowns at a
//! secret URL, for Apple Calendar, Fantastical and the like.

mod common;

use axum::http::StatusCode;
use common::Harness;
use serde_json::json;

/// Creates an entry from fields (titles may hold `;` and `,`).
async fn create(h: &Harness, fields: serde_json::Value) {
    let (status, body) = h.post("/api/v1/entries", fields).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

/// The feed path shown on the Settings page.
async fn feed_path(h: &Harness) -> String {
    let html = h.html("/settings").await;
    let start = html.find("/calendar/").expect("feed link on Settings");
    let end = start + html[start..].find(".ics").expect("ends in .ics") + 4;
    html[start..end].to_string()
}

/// The feed with folded lines joined back up, as a client reads it.
async fn feed(h: &Harness) -> String {
    let (status, body) = h.page(&feed_path(h).await).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body.replace("\r\n ", "")
}

#[tokio::test]
async fn a_custom_repeat_becomes_an_interval_rule() {
    let h = Harness::new();
    h.add("Standup 7/1/2026 9am *2w").await;
    let body = feed(&h).await;
    assert!(body.contains("RRULE:FREQ=WEEKLY;INTERVAL=2\r\n"), "{body}");
}

#[tokio::test]
async fn settings_offers_a_subscribe_link() {
    let h = Harness::new();
    let html = h.html("/settings").await;
    let path = feed_path(&h).await;
    assert!(
        html.contains(&format!("webcal://countdown.test{path}")),
        "{html}"
    );
    assert_eq!(feed_path(&h).await, path, "the link is stable");
}

#[tokio::test]
async fn the_feed_lists_countdowns_as_events() {
    let h = Harness::new();
    let lease = h.add("Lease end 12/1/2026").await;
    h.add("Launch 7/20/2026 9pm PST").await;
    create(
        &h,
        json!({ "title": "Mom's birthday", "date": "3/4/2027", "repeats_yearly": true }),
    )
    .await;
    let body = feed(&h).await;

    assert!(
        body.starts_with("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n"),
        "{body}"
    );
    assert!(body.ends_with("END:VCALENDAR\r\n"), "{body}");
    assert!(body.contains("X-WR-CALNAME:Countdown\r\n"));
    assert_eq!(body.matches("BEGIN:VEVENT").count(), 3, "{body}");
    let uid = format!("UID:countdown-{}@countdown.test\r\n", lease["id"]);
    assert!(body.contains(&uid), "{body}");
    assert!(body.contains("SUMMARY:Lease end\r\n"));
    assert!(
        body.contains("DTSTART;VALUE=DATE:20261201\r\nDTEND;VALUE=DATE:20261202\r\n"),
        "{body}"
    );
    // 9 PM PDT on Jul 20 is 04:00 UTC on Jul 21.
    assert!(body.contains("DTSTART:20260721T040000Z\r\n"), "{body}");
    assert!(body.contains("SUMMARY:Mom's birthday\r\n"));
    assert!(body.contains("RRULE:FREQ=YEARLY\r\n"), "{body}");
    let url = format!("URL:https://countdown.test/entries/{}\r\n", lease["id"]);
    assert!(body.contains(&url), "{body}");
}

#[tokio::test]
async fn alerts_become_calendar_alarms() {
    let h = Harness::new();
    // Date-only: alerts fire at the 9:00 AM alert time, so a day-of
    // alert is 9 hours after the all-day event starts, and 1d is 15
    // hours before it.
    h.add("Lease end 12/1/2026 @1d").await;
    // Timed: 2h before 9 PM, and at the time itself.
    h.add("Launch 7/20/2026 9pm PST @2h").await;
    h.add("Quiet 12/2/2026 @!0").await;
    let body = feed(&h).await;

    let events: Vec<&str> = body.split("BEGIN:VEVENT").skip(1).collect();
    let alarms = |summary: &str| -> Vec<String> {
        let event = events.iter().find(|e| e.contains(summary)).unwrap();
        event
            .lines()
            .filter_map(|l| l.strip_prefix("TRIGGER:"))
            .map(str::to_string)
            .collect()
    };
    assert_eq!(alarms("SUMMARY:Lease end"), ["-PT15H", "PT9H"], "{body}");
    assert_eq!(alarms("SUMMARY:Launch"), ["-PT2H", "PT0S"], "{body}");
    assert!(alarms("SUMMARY:Quiet").is_empty(), "{body}");
    assert_eq!(body.matches("BEGIN:VALARM").count(), 4, "{body}");
    assert_eq!(body.matches("ACTION:DISPLAY").count(), 4, "{body}");
    assert!(
        body.contains("DESCRIPTION:Lease end\r\nEND:VALARM"),
        "{body}"
    );
}

#[tokio::test]
async fn text_is_escaped_and_long_lines_are_folded() {
    let h = Harness::new();
    let title = "Trip; Paris, Lyon and a very long name that runs past seventy-five octets";
    create(&h, json!({ "title": title, "date": "12/1/2026" })).await;
    let (_, raw) = h.page(&feed_path(&h).await).await;
    assert!(raw.lines().all(|l| l.len() <= 75), "{raw}");
    let body = raw.replace("\r\n ", "");
    assert!(
        body.contains("SUMMARY:Trip\\; Paris\\, Lyon and a very long name"),
        "{body}"
    );
}

#[tokio::test]
async fn trashed_and_archived_entries_are_left_out() {
    let h = Harness::new();
    let gone = h.add("Gone 12/1/2026").await;
    let old = h.add("Old 12/2/2026").await;
    h.add("Kept 12/3/2026").await;
    h.form(&format!("/entries/{}/trash", gone["id"]), &[]).await;
    h.form(&format!("/entries/{}/archive", old["id"]), &[])
        .await;
    let body = feed(&h).await;
    assert_eq!(body.matches("BEGIN:VEVENT").count(), 1, "{body}");
    assert!(body.contains("SUMMARY:Kept"));
}

#[tokio::test]
async fn a_wrong_token_is_not_found_and_reset_replaces_the_link() {
    let h = Harness::new();
    let path = feed_path(&h).await;
    assert_eq!(h.page("/calendar/nope.ics").await.0, StatusCode::NOT_FOUND);

    let res = h.form("/settings/calendar/reset", &[]).await;
    assert_eq!(res.status, StatusCode::SEE_OTHER, "{}", res.body);
    assert_eq!(h.page(&path).await.0, StatusCode::NOT_FOUND);
    let new = feed_path(&h).await;
    assert_ne!(new, path);
    assert_eq!(h.page(&new).await.0, StatusCode::OK);
}
