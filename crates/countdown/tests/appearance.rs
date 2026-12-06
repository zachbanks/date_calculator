//! Appearance: the theme (System, Light, Dark, One Dark, Tokyo Night)
//! and the bundled Inter font.

mod common;

use axum::http::StatusCode;
use common::Harness;

#[tokio::test]
async fn the_theme_follows_the_system_until_one_is_chosen() {
    let h = Harness::new();
    let html = h.html("/").await;
    assert!(
        html.contains("<link rel=\"stylesheet\" href=\"/theme.css\">"),
        "{html}"
    );
    let css = h.get_raw("/theme.css").await;
    assert_eq!(css.status, StatusCode::OK);
    assert_eq!(css.content_type.as_deref(), Some("text/css"));
    assert!(
        !css.body.contains("--bg"),
        "System adds nothing: {}",
        css.body
    );

    let settings = h.html("/settings").await;
    for name in ["System", "Light", "Dark", "One Dark", "Tokyo Night"] {
        assert!(
            settings.contains(&format!(">{name}<")),
            "{name}: {settings}"
        );
    }
    assert!(settings.contains("aria-pressed=\"true\" name=\"theme\" value=\"system\""));

    let res = h.form("/settings/theme", &[("theme", "tokyo-night")]).await;
    assert_eq!(res.status, StatusCode::SEE_OTHER);
    let css = h.get_raw("/theme.css").await;
    assert!(css.body.contains("--bg: #1a1b26"), "{}", css.body);
    assert!(
        h.html("/settings")
            .await
            .contains("aria-pressed=\"true\" name=\"theme\" value=\"tokyo-night\"")
    );
}

#[tokio::test]
async fn an_unknown_theme_is_rejected() {
    let h = Harness::new();
    let res = h.form("/settings/theme", &[("theme", "vaporwave")]).await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", res.body);
}

#[tokio::test]
async fn inter_is_served_from_the_app() {
    let h = Harness::new();
    let res = h.get_raw("/assets/InterVariable.woff2").await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.content_type.as_deref(), Some("font/woff2"));
    let css = h.get_raw("/assets/style.css").await;
    assert!(
        css.body.contains("font-family: \"Inter\""),
        "the font is declared"
    );
}

#[tokio::test]
async fn choosing_a_theme_reloads_the_page_so_its_colours_load() {
    // htmx swaps only the body on a boosted form, so the head's
    // /theme.css link would keep the old theme.
    let h = Harness::new();
    let settings = h.html("/settings").await;
    let form = r#"<form class="themes" method="post" action="/settings/theme" hx-boost="false">"#;
    assert!(settings.contains(form), "{settings}");
}
