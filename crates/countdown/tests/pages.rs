//! The Templates, Settings and Calculator pages, through the router.

mod common;

use axum::http::StatusCode;
use common::{Harness, alert_statuses, pairs};
use serde_json::{Value, json};

async fn template(h: &Harness, name: &str) -> Value {
    h.get("/api/v1/templates")
        .await
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == name)
        .cloned()
        .unwrap_or(Value::Null)
}

#[tokio::test]
async fn templates_page_lists_the_starters_and_the_default() {
    let h = Harness::new();
    let html = h.html("/templates").await;
    for name in ["Default", "Renewal", "Event"] {
        assert!(
            html.contains(&format!("value=\"{name}\"")),
            "{name}: {html}"
        );
    }
    assert!(html.contains("90d,60d,30d,7d\""), "{html}");
    assert!(html.contains("m (minutes)"), "offset help: {html}");
}

#[tokio::test]
async fn templates_are_created_edited_made_default_and_deleted() {
    let h = Harness::new();
    let fields = [
        ("name", "Lease"),
        ("offsets", "60d,30d"),
        ("channels", ""),
        ("color", ""),
        ("priority", "normal"),
        ("repeats", "no"),
    ];
    let res = h.form("/templates", &fields).await;
    assert_eq!(res.status, StatusCode::SEE_OTHER, "{}", res.body);
    assert_eq!(res.location.as_deref(), Some("/templates"));
    let lease = template(&h, "Lease").await;
    assert_eq!(lease["offsets"], json!(["60d", "30d", "0"]));
    let path = format!("/templates/{}", lease["id"]);

    let mut edit = fields;
    edit[1] = ("offsets", "14d");
    edit[5] = ("repeats", "yes");
    h.form(&path, &edit).await;
    let lease = template(&h, "Lease").await;
    assert_eq!(lease["offsets"], json!(["14d", "0"]));
    assert_eq!(lease["repeats_yearly"], true);

    h.form(&format!("{path}/default"), &[]).await;
    let gym = h.add("Gym 12/31/2026").await;
    assert_eq!(gym["template"], "Lease");
    assert_eq!(
        alert_statuses(&gym),
        pairs(&[("14d", "pending"), ("0", "pending")])
    );

    let default = template(&h, "Default").await;
    let res = h
        .form(&format!("/templates/{}/delete", default["id"]), &[])
        .await;
    assert_eq!(res.status, StatusCode::SEE_OTHER);
    assert_eq!(template(&h, "Default").await, Value::Null);
}

#[tokio::test]
async fn template_errors_are_shown_on_the_page() {
    let h = Harness::new();
    let res = h
        .form("/templates", &[("name", "Default"), ("offsets", "1d")])
        .await;
    assert_eq!(res.status, StatusCode::CONFLICT, "{}", res.body);
    assert!(res.body.contains("already exists"), "{}", res.body);

    let res = h
        .form("/templates", &[("name", "Bad"), ("offsets", "1q")])
        .await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(res.body.contains("class=\"error\""), "{}", res.body);

    let lease = template(&h, "Default").await;
    let res = h
        .form(&format!("/templates/{}/delete", lease["id"]), &[])
        .await;
    assert_eq!(res.status, StatusCode::CONFLICT);
    assert!(res.body.contains("default template"), "{}", res.body);
}

#[tokio::test]
async fn settings_page_shows_and_saves_the_settings() {
    let h = Harness::new();
    let html = h.html("/settings").await;
    assert!(html.contains("value=\"America/New_York\""), "{html}");
    assert!(html.contains("value=\"09:00\""), "{html}");

    let res = h
        .form(
            "/settings",
            &[
                ("home_zone", "America/Chicago"),
                ("alert_time", "08:30"),
                ("default_channels", "ha,pushover"),
            ],
        )
        .await;
    assert_eq!(res.status, StatusCode::SEE_OTHER, "{}", res.body);
    assert_eq!(res.location.as_deref(), Some("/settings"));
    let s = h.get("/api/v1/settings").await;
    assert_eq!(s["home_zone"], "America/Chicago");
    assert_eq!(s["alert_time"], "08:30");
    assert_eq!(s["default_channels"], json!(["ha", "pushover"]));

    let res = h
        .form(
            "/settings",
            &[
                ("home_zone", "Mars/Base"),
                ("alert_time", "08:30"),
                ("default_channels", "ha"),
            ],
        )
        .await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(res.body.contains("Mars/Base"), "{}", res.body);
}

#[tokio::test]
async fn calculator_shows_the_same_lines_as_dcalc() {
    let h = Harness::new();
    let html = h.html("/calculator").await;
    assert!(html.contains("name=\"end\""), "{html}");

    let html = h.html("/calculator?start=yd&end=%2B10w&in=").await;
    assert!(html.contains("Start: Tuesday, July 07, 2026"), "{html}");
    assert!(
        html.contains("Wed, Sept 16, 2026 :: 2 months, 9 days (71 total days)"),
        "{html}"
    );

    let html = h.html("/calculator/result?start=&end=9pm+PST&in=UTC").await;
    assert!(
        html.contains("To:   Thursday, July 09, 2026 04:00 UTC"),
        "{html}"
    );
    assert!(!html.contains("<nav"), "a fragment, not a page: {html}");

    let html = h.html("/calculator/result?start=&end=blah&in=").await;
    assert!(html.contains("class=\"error\""), "{html}");
}
