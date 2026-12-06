//! The entry page shows the entry; Edit (E) opens the form on its own
//! page. The color field is a picker.

mod common;

use axum::http::StatusCode;
use common::Harness;

async fn entry(h: &Harness, line: &str) -> String {
    format!("/entries/{}", h.add(line).await["id"])
}

#[tokio::test]
async fn the_entry_page_has_an_edit_button_and_no_form() {
    let h = Harness::new();
    let path = entry(&h, "Dentist 7/15/2026").await;
    let html = h.html(&path).await;
    assert!(
        !html.contains(r#"name="title""#),
        "no form on the page: {html}"
    );
    let button = format!(r#"href="{path}/edit""#);
    assert!(html.contains(&button), "{html}");
    assert!(html.contains("Edit<kbd>E</kbd>"), "{html}");
}

#[tokio::test]
async fn the_edit_page_saves_to_the_entry_and_can_cancel() {
    let h = Harness::new();
    let path = entry(&h, "Dentist 7/15/2026").await;
    let html = h.html(&format!("{path}/edit")).await;
    assert!(html.contains(&format!(r#"action="{path}""#)), "{html}");
    assert!(html.contains(r#"name="title" value="Dentist""#), "{html}");
    assert!(
        html.contains(&format!(r#"href="{path}""#)),
        "cancel goes back: {html}"
    );

    let res = h.form(&path, &[("title", "Dentist visit")]).await;
    assert_eq!(res.location.as_deref(), Some(path.as_str()), "{}", res.body);

    let res = h.form(&path, &[("date", "not a date at all")]).await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        res.body.contains(r#"value="not a date at all""#),
        "the edit form again: {}",
        res.body
    );
}

#[tokio::test]
async fn an_unknown_entry_has_no_edit_page() {
    let h = Harness::new();
    assert_eq!(h.page("/entries/999/edit").await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn color_is_picked_from_swatches_or_a_custom_color() {
    let h = Harness::new();
    let path = entry(&h, "Dentist 7/15/2026").await;
    let html = h.html(&format!("{path}/edit")).await;
    assert!(html.contains(r#"class="color-picker""#), "{html}");
    assert!(
        html.contains(r#"type="radio" name="color" value="" checked"#),
        "blank follows the template: {html}"
    );
    assert!(
        html.contains(r##"type="radio" name="color" value="#3b82f6""##),
        "{html}"
    );
    assert!(html.contains(r#"type="color""#), "a custom picker: {html}");

    h.form(&path, &[("color", "#3b82f6")]).await;
    let html = h.html(&format!("{path}/edit")).await;
    assert!(html.contains(r##"value="#3b82f6" checked"##), "{html}");

    // A color that isn't a swatch is the custom choice, checked.
    h.form(&path, &[("color", "#123456")]).await;
    let html = h.html(&format!("{path}/edit")).await;
    assert!(
        html.contains(r##"type="radio" name="color" value="#123456" checked"##),
        "{html}"
    );
    assert!(html.contains(r##"type="color" value="#123456""##), "{html}");
    assert!(
        html.contains(r#"style="--swatch: #123456""#),
        "shows the color: {html}"
    );
}

#[tokio::test]
async fn template_colors_use_the_picker_too() {
    let h = Harness::new();
    let html = h.html("/templates").await;
    assert!(html.contains(r#"class="color-picker""#), "{html}");
}
