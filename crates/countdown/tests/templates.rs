//! Templates: create, edit, delete, and the default template.

mod common;

use axum::http::{Method, StatusCode};
use common::{Harness, alert_statuses, pairs};
use serde_json::json;

#[tokio::test]
async fn templates_can_be_created_and_edited() {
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
    assert_eq!(lease["offsets"], json!(["60d", "30d", "0"]));
    let apt = h.add("Apt lease 12/31/2026 #lease").await;
    assert_eq!(apt["template"], "Lease");

    // Editing the template re-computes its entries' alerts.
    let lease_path = format!("/api/v1/templates/{}", lease["id"]);
    let (status, _) = h.patch(&lease_path, json!({ "offsets": "14d" })).await;
    assert_eq!(status, StatusCode::OK);
    let apt = h.get(&format!("/api/v1/entries/{}", apt["id"])).await;
    assert_eq!(
        alert_statuses(&apt),
        pairs(&[("14d", "pending"), ("0", "pending")])
    );
}

#[tokio::test]
async fn the_default_template_cant_be_deleted_and_names_are_unique() {
    let h = Harness::new();
    let default_path = format!("/api/v1/templates/{}", template_id(&h, "Default").await);
    let (status, body) = h.call(Method::DELETE, &default_path, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    let (status, body) = h
        .post(
            "/api/v1/templates",
            json!({ "name": "default", "offsets": "1d" }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
}

#[tokio::test]
async fn deleting_a_template_moves_its_entries_to_the_default() {
    let h = Harness::new();
    let passport = h.add("Passport 3/1/2027 #renewal").await;
    let path = format!("/api/v1/templates/{}", template_id(&h, "Renewal").await);
    let (status, _) = h.call(Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let passport = h.get(&format!("/api/v1/entries/{}", passport["id"])).await;
    assert_eq!(passport["template"], "Default");
    assert_eq!(passport["offsets"], json!(["30d", "7d", "1d", "0"]));
}

#[tokio::test]
async fn entries_without_a_template_follow_the_current_default() {
    let h = Harness::new();
    let plain = h.add("Plain 12/31/2026").await;
    let picked = h.add("Picked 12/31/2026 #event").await;
    let plain_path = format!("/api/v1/entries/{}", plain["id"]);
    let picked_path = format!("/api/v1/entries/{}", picked["id"]);
    assert_eq!(plain["template"], "Default");

    let (_, lease) = h
        .post(
            "/api/v1/templates",
            json!({ "name": "Lease", "offsets": "14d" }),
        )
        .await;
    h.post(
        &format!("/api/v1/templates/{}/default", lease["id"]),
        json!({}),
    )
    .await;
    let plain = h.get(&plain_path).await;
    assert_eq!(plain["template"], "Lease");
    assert_eq!(
        alert_statuses(&plain),
        pairs(&[("14d", "pending"), ("0", "pending")])
    );
    assert_eq!(h.get(&picked_path).await["template"], "Event");

    // Clearing a chosen template falls back to the default too.
    let (_, picked) = h.patch(&picked_path, json!({ "template": null })).await;
    assert_eq!(picked["template"], "Lease");
    assert_eq!(
        alert_statuses(&picked),
        pairs(&[("14d", "pending"), ("0", "pending")])
    );
}

async fn template_id(h: &Harness, name: &str) -> i64 {
    h.get("/api/v1/templates")
        .await
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == name)
        .unwrap()["id"]
        .as_i64()
        .unwrap()
}
