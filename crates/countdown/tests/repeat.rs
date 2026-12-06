//! Repeating entries on a custom schedule: every N days, weeks, months
//! or years. The harness clock starts at Wed Jul 8 2026, 10:00 New York.

mod common;

use axum::http::StatusCode;
use common::{Harness, alert_statuses, pairs, utc};
use countdown::store::Store;
use serde_json::json;

#[tokio::test]
async fn a_repeat_rolls_the_entry_to_its_next_occurrence() {
    let h = Harness::new();
    let e = h.add("Standup 7/1/2026 9am *2w @1h").await;
    assert_eq!(e["repeat"], "2w");
    assert_eq!(e["repeat_text"], "Every 2 Weeks");
    assert_eq!(
        e["target"]["local"], "2026-07-15T09:00:00",
        "July 1 is over"
    );
    let path = format!("/api/v1/entries/{}", e["id"]);

    h.tick_at(utc(2026, 7, 15, 14, 0)).await;
    let e = h.get(&path).await;
    assert_eq!(e["state"], "active");
    assert_eq!(e["target"]["local"], "2026-07-29T09:00:00");
    assert_eq!(
        alert_statuses(&e),
        pairs(&[("1h", "pending"), ("0", "pending")])
    );
}

#[tokio::test]
async fn months_count_from_the_first_date_without_drifting() {
    let h = Harness::new();
    let e = h.add("Rent 5/31/2026 *monthly").await;
    assert_eq!(e["target"]["local"], "2026-07-31T00:00:00");
    let path = format!("/api/v1/entries/{}", e["id"]);
    h.tick_at(utc(2026, 9, 1, 12, 0)).await;
    assert_eq!(h.get(&path).await["target"]["local"], "2026-09-30T00:00:00");
    h.tick_at(utc(2026, 10, 1, 12, 0)).await;
    assert_eq!(h.get(&path).await["target"]["local"], "2026-10-31T00:00:00");
}

#[tokio::test]
async fn the_api_sets_and_clears_a_repeat() {
    let h = Harness::new();
    let (status, e) = h
        .post(
            "/api/v1/entries",
            json!({ "line": "Water plants 7/10/2026", "repeat": "3d" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{e}");
    assert_eq!(e["repeat"], "3d");
    let path = format!("/api/v1/entries/{}", e["id"]);

    let (_, e) = h.patch(&path, json!({ "repeat": "1w" })).await;
    assert_eq!(e["repeat"], "1w");
    assert_eq!(
        e["target"]["local"], "2026-07-10T00:00:00",
        "the date stays"
    );

    let (_, e) = h.patch(&path, json!({ "repeat": "" })).await;
    assert_eq!(e["repeat"], json!(null));
    assert_eq!(e["overrides"]["repeat"], true, "set to never on the entry");

    let (status, e) = h.patch(&path, json!({ "repeat": "every tuesday" })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{e}");
}

#[tokio::test]
async fn the_page_and_the_form_show_the_repeat() {
    let h = Harness::new();
    let e = h.add("Standup 7/1/2026 9am *2w").await;
    assert!(h.html("/cards").await.contains("Every 2 Weeks"));

    let path = format!("/entries/{}", e["id"]);
    let page = h.html(&format!("{path}/edit")).await;
    assert!(page.contains("name=\"repeat\" value=\"2w\""), "{page}");
    assert!(page.contains("<datalist id=\"repeat-presets\">"), "{page}");

    let mut fields = form_fields(&h, &path).await;
    set(&mut fields, "repeat", "1mo");
    let res = h.form(&path, &as_refs(&fields)).await;
    assert_eq!(res.status, StatusCode::SEE_OTHER, "{}", res.body);
    let e = h.get(&format!("/api/v1{path}")).await;
    assert_eq!(e["repeat"], "1mo");

    set(&mut fields, "repeat", "never");
    h.form(&path, &as_refs(&fields)).await;
    let e = h.get(&format!("/api/v1{path}")).await;
    assert_eq!(e["repeat"], json!(null));
}

#[tokio::test]
async fn templates_repeat_on_a_schedule_too() {
    let h = Harness::new();
    let fields = [
        ("name", "Bills"),
        ("offsets", "3d"),
        ("channels", ""),
        ("color", ""),
        ("priority", "normal"),
        ("repeat", "1mo"),
    ];
    let res = h.form("/templates", &fields).await;
    assert_eq!(res.status, StatusCode::SEE_OTHER, "{}", res.body);
    let e = h.add("Phone bill 7/20/2026 #Bills").await;
    assert_eq!(e["repeat"], "1mo");
    assert_eq!(e["overrides"]["repeat"], false);
}

#[tokio::test]
async fn yearly_entries_from_before_custom_repeats_keep_their_date() {
    let mut h = Harness::new();
    let (_, e) = h
        .post(
            "/api/v1/entries",
            json!({ "line": "Anniversary 3/14/2026", "repeats_yearly": true }),
        )
        .await;
    assert_eq!(e["repeat"], "1y");
    let path = format!("/api/v1/entries/{}", e["id"]);
    downgrade_to_v2(&h);

    h.restart();
    let e = h.get(&path).await;
    assert_eq!(e["repeat"], "1y");
    assert_eq!(e["target"]["local"], "2027-03-14T00:00:00");
    assert_eq!(e["occurrence"], 1);
    Store::open(&h.db_path()).unwrap();
}

/// Turns the database back into a version 2 one: a yes/no
/// `repeats_yearly` column, and no stored current occurrence.
fn downgrade_to_v2(h: &Harness) {
    let conn = rusqlite::Connection::open(h.db_path()).unwrap();
    conn.execute_batch(
        "ALTER TABLE entries ADD COLUMN repeats_yearly INTEGER;
         UPDATE entries SET repeats_yearly = CASE repeat WHEN '1y' THEN 1 WHEN '' THEN 0 END;
         ALTER TABLE entries DROP COLUMN repeat;
         ALTER TABLE entries DROP COLUMN current_local;
         ALTER TABLE entries DROP COLUMN group_name;
         ALTER TABLE templates ADD COLUMN repeats_yearly INTEGER NOT NULL DEFAULT 0;
         ALTER TABLE templates DROP COLUMN repeat;
         PRAGMA user_version = 2;",
    )
    .unwrap();
}

/// The entry form's fields as the page fills them.
async fn form_fields(h: &Harness, path: &str) -> Vec<(String, String)> {
    let e = h.get(&format!("/api/v1{path}")).await;
    let text = |k: &str| e[k].as_str().unwrap_or_default().to_string();
    vec![
        ("title".into(), text("title")),
        ("date".into(), text("date_text")),
        ("note".into(), text("note")),
        ("urls".into(), String::new()),
        ("template".into(), String::new()),
        ("color".into(), String::new()),
        ("offsets".into(), String::new()),
        ("channels".into(), String::new()),
        ("priority".into(), String::new()),
        ("repeat".into(), text("repeat")),
    ]
}

fn set(fields: &mut [(String, String)], key: &str, value: &str) {
    for (k, v) in fields.iter_mut() {
        if k == key {
            *v = value.to_string();
        }
    }
}

fn as_refs(fields: &[(String, String)]) -> Vec<(&str, &str)> {
    fields
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect()
}
