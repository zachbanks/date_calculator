//! The JSON API: auth, quick add, validation, and the parse endpoint.

mod common;

use axum::http::{Method, StatusCode};
use common::{Harness, PUBLIC_URL, alert_statuses, pairs};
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
