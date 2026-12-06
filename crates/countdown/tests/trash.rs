//! Emptying the trash, and deleting one trashed entry for good.

mod common;

use axum::http::StatusCode;
use common::Harness;

fn entry_path(e: &serde_json::Value) -> String {
    format!("/entries/{}", e["id"])
}

async fn trashed(h: &Harness, line: &str) -> serde_json::Value {
    let e = h.add(line).await;
    h.form(&format!("{}/trash", entry_path(&e)), &[]).await;
    e
}

async fn exists(h: &Harness, e: &serde_json::Value) -> bool {
    h.page(&entry_path(e)).await.0 == StatusCode::OK
}

#[tokio::test]
async fn empty_trash_deletes_only_trashed_entries() {
    let h = Harness::new();
    let gone = [
        trashed(&h, "Old 7/20/2026").await,
        trashed(&h, "Older 7/21/2026").await,
    ];
    let kept = h.add("Dentist 7/15/2026").await;
    let archived = h.add("Taxes 7/16/2026").await;
    h.form(&format!("{}/archive", entry_path(&archived)), &[])
        .await;

    let res = h.form("/trash/empty", &[]).await;
    assert_eq!(res.location.as_deref(), Some("/trash"), "{}", res.body);
    for e in &gone {
        assert!(!exists(&h, e).await, "{e}");
    }
    assert!(exists(&h, &kept).await && exists(&h, &archived).await);
    assert!(h.html("/trash").await.contains("Trash is empty."));
}

#[tokio::test]
async fn one_trashed_entry_can_be_deleted_for_good() {
    let h = Harness::new();
    let gone = trashed(&h, "Old 7/20/2026").await;
    let other = trashed(&h, "Other 7/21/2026").await;
    let res = h.form(&format!("{}/delete", entry_path(&gone)), &[]).await;
    assert_eq!(res.location.as_deref(), Some("/trash"), "{}", res.body);
    assert!(!exists(&h, &gone).await);
    assert!(exists(&h, &other).await, "only that one");
}

#[tokio::test]
async fn an_entry_outside_the_trash_is_not_deleted() {
    let h = Harness::new();
    let e = h.add("Dentist 7/15/2026").await;
    let res = h.form(&format!("{}/delete", entry_path(&e)), &[]).await;
    assert_eq!(res.status, StatusCode::CONFLICT, "{}", res.body);
    assert!(exists(&h, &e).await);
}

#[tokio::test]
async fn the_trash_page_offers_both_and_asks_first() {
    let h = Harness::new();
    assert!(
        !h.html("/trash").await.contains("Empty Trash"),
        "nothing to empty"
    );
    let e = trashed(&h, "Old 7/20/2026").await;
    let html = h.html("/trash").await;
    assert!(html.contains(r#"action="/trash/empty""#), "{html}");
    let delete = format!(r#"action="{}/delete""#, entry_path(&e));
    assert!(html.contains(&delete), "{html}");
    let restore = format!(r#"action="{}/restore""#, entry_path(&e));
    assert!(html.contains(&restore), "{html}");
    assert!(
        html.matches("data-confirm=").count() >= 2,
        "both ask first: {html}"
    );
}

#[tokio::test]
async fn a_trashed_entry_page_can_delete_it_for_good() {
    let h = Harness::new();
    let e = trashed(&h, "Old 7/20/2026").await;
    let html = h.html(&entry_path(&e)).await;
    let delete = format!(r#"action="{}/delete""#, entry_path(&e));
    assert!(
        html.contains(&delete) && html.contains("Delete Forever"),
        "{html}"
    );
}
