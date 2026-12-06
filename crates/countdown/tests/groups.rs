//! Groups: entries collected under a name, shown as one bordered section.

mod common;

use axum::http::StatusCode;
use common::Harness;
use serde_json::json;

#[tokio::test]
async fn quick_add_and_the_api_set_the_group() {
    let h = Harness::new();
    let e = h.add("Oil change 8/1/2026 /Car").await;
    assert_eq!(e["group"], "Car");
    let path = format!("/api/v1/entries/{}", e["id"]);

    let (_, e) = h.patch(&path, json!({ "group": "  Home repairs " })).await;
    assert_eq!(e["group"], "Home repairs");
    let (_, e) = h.patch(&path, json!({ "group": "" })).await;
    assert_eq!(e["group"], json!(null));

    let long = "x".repeat(41);
    let (status, _) = h.patch(&path, json!({ "group": long })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (_, e) = h
        .post(
            "/api/v1/entries",
            json!({ "line": "Taxes 4/15/2027", "group": "Money" }),
        )
        .await;
    assert_eq!(e["group"], "Money");
}

#[tokio::test]
async fn the_board_shows_each_group_as_one_bordered_section() {
    let h = Harness::new();
    h.add("Loose 7/20/2026").await;
    h.add("Oil change 8/1/2026 /Car").await;
    h.add("Registration 9/1/2026 /Car").await;
    h.add("Furnace filter 7/30/2026 /Home").await;

    let html = h.html("/cards").await;
    let sections: Vec<&str> = html.split("<section class=\"group\"").collect();
    assert_eq!(sections.len(), 3, "two group sections: {html}");
    assert!(sections[0].contains("Loose"), "ungrouped cards come first");
    assert!(!sections[0].contains("Oil change"));
    assert!(sections[1].contains(">Car<") && sections[1].contains("Oil change"));
    assert!(sections[1].contains("Registration") && !sections[1].contains("Furnace"));
    assert!(sections[2].contains(">Home<") && sections[2].contains("Furnace filter"));
}

#[tokio::test]
async fn the_entry_form_sets_the_group_and_suggests_names() {
    let h = Harness::new();
    h.add("Oil change 8/1/2026 /Car").await;
    let e = h.add("Tires 10/1/2026").await;
    let path = format!("/entries/{}", e["id"]);

    let page = h.html(&format!("{path}/edit")).await;
    assert!(page.contains("name=\"group\" value=\"\""), "{page}");
    assert!(
        page.contains("<datalist id=\"group-names\"><option value=\"Car\">"),
        "{page}"
    );

    let res = h
        .form(
            &path,
            &[("title", "Tires"), ("date", "10/1/2026"), ("group", "Car")],
        )
        .await;
    assert_eq!(res.status, StatusCode::SEE_OTHER, "{}", res.body);
    let e = h.get(&format!("/api/v1{path}")).await;
    assert_eq!(e["group"], "Car");
}
