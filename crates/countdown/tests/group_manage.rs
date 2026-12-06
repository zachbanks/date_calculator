//! The group picker on the edit page, and renaming or deleting a group
//! from Settings.

mod common;

use axum::http::StatusCode;
use common::Harness;

async fn group_of(h: &Harness, e: &serde_json::Value) -> serde_json::Value {
    h.get(&format!("/api/v1/entries/{}", e["id"])).await["group"].clone()
}

#[tokio::test]
async fn the_picker_shows_each_group_none_and_a_new_group_field() {
    let h = Harness::new();
    h.add("Oil change 8/1/2026 /Car").await;
    h.add("Filter 8/2/2026 /Home").await;
    let e = h.add("Tires 10/1/2026").await;
    let html = h.html(&format!("/entries/{}/edit", e["id"])).await;
    assert!(html.contains(r#"class="group-picker""#), "{html}");
    assert!(
        html.contains(r#"type="radio" name="group" value="" checked"#),
        "none: {html}"
    );
    assert!(
        html.contains(r#"type="radio" name="group" value="Car""#),
        "{html}"
    );
    assert!(
        html.contains(r#"type="radio" name="group" value="Home""#),
        "{html}"
    );
    assert!(html.contains(r#"name="new_group""#), "{html}");
    assert!(
        html.contains(r##"href="/settings#groups""##),
        "manage link: {html}"
    );
}

#[tokio::test]
async fn picking_a_group_or_typing_a_new_one() {
    let h = Harness::new();
    h.add("Oil change 8/1/2026 /Car").await;
    let e = h.add("Tires 10/1/2026").await;
    let path = format!("/entries/{}", e["id"]);

    h.form(&path, &[("group", "Car"), ("new_group", "")]).await;
    assert_eq!(group_of(&h, &e).await, "Car");
    let html = h.html(&format!("{path}/edit")).await;
    assert!(html.contains(r#"value="Car" checked"#), "{html}");

    // A typed name wins over the picked one.
    h.form(&path, &[("group", "Car"), ("new_group", " Boat ")])
        .await;
    assert_eq!(group_of(&h, &e).await, "Boat");

    h.form(&path, &[("group", "")]).await;
    assert_eq!(group_of(&h, &e).await, serde_json::Value::Null);
}

#[tokio::test]
async fn settings_lists_groups_with_counts_rename_and_delete() {
    let h = Harness::new();
    h.add("Oil change 8/1/2026 /Car").await;
    h.add("Registration 9/1/2026 /Car").await;
    let html = h.html("/settings").await;
    assert!(html.contains(r#"id="groups""#), "{html}");
    assert!(html.contains(r#"action="/groups/rename""#), "{html}");
    assert!(html.contains(r#"name="to" value="Car""#), "{html}");
    assert!(html.contains("2 Countdowns"), "{html}");
    assert!(html.contains(r#"action="/groups/delete""#), "{html}");
    assert!(html.contains("data-confirm="), "{html}");
}

#[tokio::test]
async fn renaming_a_group_moves_its_countdowns_and_can_merge() {
    let h = Harness::new();
    let car = h.add("Oil change 8/1/2026 /Car").await;
    let truck = h.add("Truck 8/3/2026 /Truck").await;
    let res = h
        .form("/groups/rename", &[("from", "Car"), ("to", " Vehicles ")])
        .await;
    assert_eq!(
        res.location.as_deref(),
        Some("/settings#groups"),
        "{}",
        res.body
    );
    assert_eq!(group_of(&h, &car).await, "Vehicles");

    h.form("/groups/rename", &[("from", "Truck"), ("to", "Vehicles")])
        .await;
    assert_eq!(group_of(&h, &truck).await, "Vehicles", "merged");

    let res = h
        .form("/groups/rename", &[("from", "Vehicles"), ("to", "")])
        .await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY, "a blank name");
    let long = "x".repeat(41);
    let res = h
        .form("/groups/rename", &[("from", "Vehicles"), ("to", &long)])
        .await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn deleting_a_group_keeps_its_countdowns_ungrouped() {
    let h = Harness::new();
    let car = h.add("Oil change 8/1/2026 /Car").await;
    let res = h.form("/groups/delete", &[("name", "Car")]).await;
    assert_eq!(
        res.location.as_deref(),
        Some("/settings#groups"),
        "{}",
        res.body
    );
    assert_eq!(group_of(&h, &car).await, serde_json::Value::Null);
    assert_eq!(
        h.get(&format!("/api/v1/entries/{}", car["id"])).await["state"],
        "active"
    );
}
