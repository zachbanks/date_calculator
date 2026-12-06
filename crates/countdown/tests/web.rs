//! The web pages: light checks of status and key content through the
//! same in-process router. The pages need no token.

mod common;

use axum::http::StatusCode;
use common::{Harness, alert_statuses, pairs, utc};
use countdown::sender::SendOutcome;
use serde_json::json;

#[tokio::test]
async fn countdowns_page_shows_cards_soonest_first() {
    let h = Harness::new();
    h.add("Passport 3/1/2027 #renewal").await;
    h.add("Dentist 7/15/2026").await;

    let html = h.html("/").await;
    assert!(html.contains("name=\"line\""), "quick-add field: {html}");
    let dentist = html.find(&card("Dentist")).expect("dentist card");
    let passport = html.find(&card("Passport")).expect("passport card");
    assert!(dentist < passport, "soonest first");
    assert!(html.contains(">7<"), "dentist days left: {html}");
    assert!(html.contains("Wednesday, July 15, 2026"));
}

#[tokio::test]
async fn pages_need_no_token_but_the_api_does() {
    let h = Harness::new();
    let (status, _) = h.page("/").await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = h.page("/api/v1/entries").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn quick_add_form_saves_and_returns_to_the_list() {
    let h = Harness::new();
    let res = h
        .form("/entries", &[("line", "Dentist recall 7/10/2026 @1d")])
        .await;
    assert_eq!(res.status, StatusCode::SEE_OTHER, "{}", res.body);
    assert_eq!(res.location.as_deref(), Some("/"));
    let html = h.html("/").await;
    assert!(html.contains(&card("Dentist recall")), "{html}");
}

#[tokio::test]
async fn quick_add_form_errors_keep_the_line() {
    let h = Harness::new();
    let res = h.form("/entries", &[("line", "Party 12/1 PST")]).await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        res.body.contains("value=\"Party 12/1 PST\""),
        "{}",
        res.body
    );
    assert!(res.body.contains("class=\"error\""), "{}", res.body);
}

#[tokio::test]
async fn preview_shows_the_parsed_line_or_its_error() {
    let h = Harness::new();
    let html = h
        .html("/preview?line=Dentist+recall+11%2F24%2F2026%2B90d+%4030d%2C7d")
        .await;
    assert!(html.contains("Dentist recall"), "{html}");
    assert!(html.contains("Monday, February 22, 2027"), "{html}");
    assert!(html.contains("30d"), "{html}");

    let html = h.html("/preview?line=Party+12%2F1+PST").await;
    assert!(html.contains("class=\"error\""), "{html}");
    let html = h.html("/preview?line=").await;
    assert!(!html.contains("error"), "{html}");
}

#[tokio::test]
async fn entry_page_shows_notes_links_and_alert_states() {
    let h = Harness::new();
    let e = h.add("Meeting 7/9/2026 @ 3pm @0").await;
    let path = format!("/entries/{}", e["id"]);
    h.app
        .update_entry(
            e["id"].as_i64().unwrap(),
            serde_json::from_value(json!({
                "note": "Agenda at https://example.com/agenda <b>",
                "urls": ["https://example.com/room"],
            }))
            .unwrap(),
        )
        .unwrap();
    h.ha.queue([SendOutcome::Permanent("401".into())]);
    h.tick_at(utc(2026, 7, 9, 19, 0)).await;

    let html = h.html(&path).await;
    assert!(html.contains("Meeting"));
    assert!(
        html.contains("<a href=\"https://example.com/agenda\""),
        "{html}"
    );
    assert!(html.contains("&lt;b&gt;"), "note is escaped: {html}");
    assert!(html.contains("href=\"https://example.com/room\""));
    assert!(html.contains("failed"), "{html}");
    assert!(html.contains("401"), "the error is shown: {html}");
}

#[tokio::test]
async fn editing_an_entry_through_the_form() {
    let h = Harness::new();
    let e = h.add("Dentist 7/15/2026").await;
    let path = format!("/entries/{}", e["id"]);
    let res = h
        .form(
            &path,
            &[
                ("title", "Dentist recall"),
                ("date", "7/20/2026"),
                ("note", ""),
                ("urls", "https://a.example\n\nhttps://b.example"),
                ("template", ""),
                ("color", "#ff8800"),
                ("offsets", "2d"),
                ("channels", ""),
                ("priority", ""),
                ("repeat", ""),
            ],
        )
        .await;
    assert_eq!(res.status, StatusCode::SEE_OTHER, "{}", res.body);
    assert_eq!(res.location.as_deref(), Some(path.as_str()));

    let entry = h.get(&format!("/api/v1{path}")).await;
    assert_eq!(entry["title"], "Dentist recall");
    assert_eq!(entry["countdown"]["value"], "12");
    assert_eq!(
        entry["urls"],
        json!(["https://a.example", "https://b.example"])
    );
    assert_eq!(entry["color"], "#ff8800");
    assert_eq!(
        alert_statuses(&entry),
        pairs(&[("2d", "pending"), ("0", "pending")])
    );
    assert_eq!(entry["overrides"]["channels"], false);
}

#[tokio::test]
async fn a_bad_edit_shows_the_error_and_saves_nothing() {
    let h = Harness::new();
    let e = h.add("Dentist 7/15/2026").await;
    let path = format!("/entries/{}", e["id"]);
    let res = h
        .form(&path, &[("title", "Dentist"), ("date", "someday")])
        .await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(res.body.contains("class=\"error\""), "{}", res.body);
    assert!(res.body.contains("value=\"someday\""), "{}", res.body);
    let entry = h.get(&format!("/api/v1{path}")).await;
    assert_eq!(entry["countdown"]["value"], "7");
}

#[tokio::test]
async fn trash_restore_and_archive_from_the_pages() {
    let h = Harness::new();
    let e = h.add("Dentist 7/15/2026").await;
    let path = format!("/entries/{}", e["id"]);

    let res = h.form(&format!("{path}/trash"), &[]).await;
    let undo = format!("/?undone={}", e["id"]);
    assert_eq!(res.location.as_deref(), Some(undo.as_str()));
    let html = h.html(&undo).await;
    assert!(!html.contains(&card("Dentist")), "{html}");
    assert!(
        html.contains(&format!("action=\"{path}/restore\"")),
        "an undo button: {html}"
    );
    assert!(h.html("/trash").await.contains(&card("Dentist")));

    let res = h.form(&format!("{path}/restore"), &[]).await;
    assert_eq!(res.location.as_deref(), Some(path.as_str()));
    assert!(h.html("/").await.contains(&card("Dentist")));

    let res = h.form(&format!("{path}/archive"), &[]).await;
    assert_eq!(res.status, StatusCode::SEE_OTHER, "{}", res.body);
    assert!(!h.html("/").await.contains(&card("Dentist")));
    assert_eq!(h.get(&format!("/api/v1{path}")).await["state"], "archived");
}

#[tokio::test]
async fn an_entry_can_be_pinned_to_the_default_template() {
    let h = Harness::new();
    let e = h.add("Gym 12/31/2026 #default").await;
    let path = format!("/entries/{}", e["id"]);
    let html = h.html(&format!("{path}/edit")).await;
    assert!(
        html.contains("<option value=\"Default\" selected>"),
        "the pinned template is selected: {html}"
    );

    // Saving the form as shown keeps the pin.
    h.form(&path, &[("title", "Gym"), ("template", "Default")])
        .await;
    let renewal = h
        .get("/api/v1/templates")
        .await
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "Renewal")
        .unwrap()["id"]
        .clone();
    h.form(&format!("/templates/{renewal}/default"), &[]).await;
    assert_eq!(
        h.get(&format!("/api/v1{path}")).await["template"],
        "Default"
    );
}

#[tokio::test]
async fn the_card_list_refreshes_itself() {
    let h = Harness::new();
    h.add("Dentist 7/15/2026").await;
    let html = h.html("/").await;
    assert!(html.contains("hx-get=\"/cards\""), "{html}");

    let fragment = h.html("/cards").await;
    assert!(fragment.contains(&card("Dentist")), "{fragment}");
    assert!(!fragment.contains("<nav"), "a fragment: {fragment}");
}

#[tokio::test]
async fn unknown_entries_are_a_404_page() {
    let h = Harness::new();
    let (status, body) = h.page("/entries/999").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(body.contains("entry not found"), "{body}");
}

/// The title line of a countdown card.
fn card(title: &str) -> String {
    format!("<span class=\"title\">{title}</span>")
}
