//! Appearance: the theme (System, Light, Dark, One Dark, Tokyo Night)
//! and the bundled IBM Plex fonts.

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
async fn ibm_plex_is_served_from_the_app() {
    let h = Harness::new();
    for name in ["IBMPlexSans-Variable", "IBMPlexMono-400", "IBMPlexMono-700"] {
        let res = h.get_raw(&format!("/assets/fonts/{name}.woff2")).await;
        assert_eq!(res.status, StatusCode::OK, "{name}");
        assert_eq!(res.content_type.as_deref(), Some("font/woff2"));
    }
    assert_eq!(
        h.get_raw("/assets/fonts/Nope.woff2").await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        h.get_raw("/assets/InterVariable.woff2").await.status,
        StatusCode::NOT_FOUND
    );
    let css = h.get_raw("/assets/style.css").await;
    assert!(
        css.body.contains("font-family: \"IBM Plex Sans\""),
        "sans is declared"
    );
    assert!(
        css.body.contains("font-family: \"IBM Plex Mono\""),
        "mono is declared"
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

#[tokio::test]
async fn the_clock_style_is_a_setting_not_a_button_on_the_board() {
    let h = Harness::new();
    let board = h.html("/").await;
    assert!(!board.contains("clock-mode"), "no 12 / 24 button: {board}");
    assert!(
        board.contains(r#"data-hours="24""#),
        "24-hour by default: {board}"
    );

    let settings = h.html("/settings").await;
    assert!(
        settings.contains(r#"action="/settings/clock""#),
        "{settings}"
    );
    let res = h.form("/settings/clock", &[("hours", "12")]).await;
    assert_eq!(
        res.location.as_deref(),
        Some("/settings#appearance"),
        "{}",
        res.body
    );
    assert!(h.html("/").await.contains(r#"data-hours="12""#));
    let settings = h.html("/settings").await;
    assert!(
        settings.contains(r#"name="hours" value="12" aria-pressed="true""#),
        "{settings}"
    );

    let res = h.form("/settings/clock", &[("hours", "13")]).await;
    assert_eq!(res.status, axum::http::StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn the_ui_font_is_a_setting() {
    let h = Harness::new();
    let html = h.html("/settings").await;
    assert!(html.contains(r#"action="/settings/font""#), "{html}");
    for (id, name) in [
        ("plex", "IBM Plex"),
        ("system", "System"),
        ("inter", "Inter"),
        ("geist", "Geist"),
    ] {
        assert!(
            html.contains(&format!(r#"name="font" value="{id}""#)),
            "{id}: {html}"
        );
        assert!(html.contains(name), "{name}");
    }
    assert!(
        html.contains(r#"value="plex" aria-pressed="true""#),
        "Plex is the default: {html}"
    );
    let css = h.get_raw("/theme.css").await.body;
    assert!(!css.contains("--sans"), "the default adds nothing: {css}");

    let res = h.form("/settings/font", &[("font", "geist")]).await;
    assert_eq!(
        res.location.as_deref(),
        Some("/settings#appearance"),
        "{}",
        res.body
    );
    let css = h.get_raw("/theme.css").await.body;
    assert!(css.contains(r#"--sans: "Geist""#), "{css}");
    assert!(css.contains(r#"--mono: "Geist Mono""#), "{css}");
    assert!(
        h.html("/settings")
            .await
            .contains(r#"value="geist" aria-pressed="true""#)
    );

    let res = h.form("/settings/font", &[("font", "comic-sans")]).await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn every_font_choice_has_its_files() {
    let h = Harness::new();
    let css = h.get_raw("/assets/style.css").await.body;
    for url in css
        .split("url(\"")
        .skip(1)
        .filter_map(|s| s.split('"').next())
    {
        assert_eq!(h.get_raw(url).await.status, StatusCode::OK, "{url}");
    }
    for family in [
        "Inter",
        "Geist",
        "Geist Mono",
        "JetBrains Mono",
        "Atkinson Hyperlegible Next",
    ] {
        assert!(
            css.contains(&format!("font-family: \"{family}\"")),
            "{family}"
        );
    }
}
