//! Web UI behavior: card order, the quick-add preview, wording, the live
//! timer and the command bar's data.

mod common;

use axum::http::StatusCode;
use common::Harness;
use serde_json::Value;

/// Titles of the active cards, in page order.
async fn card_titles(h: &Harness) -> Vec<String> {
    let html = h.html("/cards").await;
    html.split("class=\"title\">")
        .skip(1)
        .map(|s| s[..s.find('<').unwrap()].to_string())
        .collect()
}

#[tokio::test]
async fn the_sort_control_stays_after_a_date_sort() {
    let h = Harness::new();
    h.add("Alpha 12/1/2026").await;
    h.form("/cards/sort", &[("sort", "soonest")]).await;
    let page = h.html("/").await;
    for sort in ["soonest", "latest", "custom"] {
        assert!(
            page.contains(&format!("name=\"sort\" value=\"{sort}\"")),
            "{sort}: {page}"
        );
    }
    assert!(page.contains("aria-pressed=\"true\" name=\"sort\" value=\"soonest\""));
}

#[tokio::test]
async fn cards_sort_by_date_either_way_and_keep_the_custom_order() {
    let h = Harness::new();
    let a = h.add("Alpha 12/1/2026").await;
    let b = h.add("Bravo 12/2/2026").await;
    let c = h.add("Charlie 12/3/2026").await;
    assert_eq!(card_titles(&h).await, ["Alpha", "Bravo", "Charlie"]);

    let order = format!("{},{},{}", c["id"], a["id"], b["id"]);
    let res = h.form("/cards/order", &[("ids", &order)]).await;
    assert_eq!(res.status, StatusCode::NO_CONTENT, "{}", res.body);
    assert_eq!(card_titles(&h).await, ["Charlie", "Alpha", "Bravo"]);

    h.add("Delta 12/9/2026").await;
    assert_eq!(
        card_titles(&h).await,
        ["Delta", "Charlie", "Alpha", "Bravo"],
        "new ones go first"
    );
    let html = h.html("/").await;
    let pressed = "aria-pressed=\"true\" name=\"sort\" value=\"custom\"";
    assert!(
        html.contains(pressed) && html.contains("data-sortable"),
        "{html}"
    );

    let res = h.form("/cards/sort", &[("sort", "latest")]).await;
    assert_eq!(res.status, StatusCode::SEE_OTHER);
    assert_eq!(
        card_titles(&h).await,
        ["Delta", "Charlie", "Bravo", "Alpha"]
    );
    assert!(
        !h.html("/cards").await.contains("data-sortable"),
        "date sorts can't be dragged"
    );

    h.form("/cards/sort", &[("sort", "soonest")]).await;
    assert_eq!(
        card_titles(&h).await,
        ["Alpha", "Bravo", "Charlie", "Delta"]
    );

    h.form("/cards/sort", &[("sort", "custom")]).await;
    assert_eq!(
        card_titles(&h).await,
        ["Delta", "Charlie", "Alpha", "Bravo"],
        "the custom order is kept"
    );
}

#[tokio::test]
async fn a_bad_sort_is_rejected() {
    let h = Harness::new();
    let res = h.form("/cards/sort", &[("sort", "sideways")]).await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", res.body);
}

#[tokio::test]
async fn a_bad_order_is_rejected() {
    let h = Harness::new();
    let res = h.form("/cards/order", &[("ids", "1,x")]).await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", res.body);
}

#[tokio::test]
async fn the_preview_waits_for_a_date_before_showing_an_error() {
    let h = Harness::new();
    for line in ["D", "Dentist", "Dentist rec"] {
        let html = h
            .html(&format!("/preview?line={}", line.replace(' ', "+")))
            .await;
        assert!(!html.contains("error"), "{line}: {html}");
        assert!(html.contains("Add a date"), "{line}: {html}");
    }
    let html = h.html("/preview?line=Dentist+12%2F1%2F2026+%40xx").await;
    assert!(html.contains("error"), "a real mistake still shows: {html}");
}

#[tokio::test]
async fn reminder_chips_have_a_label_and_the_day_itself_reads_due() {
    let h = Harness::new();
    h.add("Lease end 12/1/2026 @7d").await;
    let html = h.html("/cards").await;
    assert!(
        html.contains("<div class=\"chips\"><span class=\"section-label\">Reminders</span>"),
        "{html}"
    );
    assert!(html.contains(">Due</span>"), "{html}");
    assert!(!html.contains("Day Of"), "{html}");
}

#[tokio::test]
async fn cards_show_the_title_first_then_the_days() {
    let h = Harness::new();
    h.add("Lease end 12/1/2026").await;
    let html = h.html("/cards").await;
    let title = html.find("Lease end").unwrap();
    let days = html.find("class=\"num\"").unwrap();
    assert!(title < days, "{html}");
}

#[tokio::test]
async fn wording_is_title_case() {
    let h = Harness::new();
    let e = h.add("Lease end 12/1/2026").await;
    let html = h.html(&format!("/entries/{}", e["id"])).await;
    assert!(html.contains(">Pending<"), "{html}");
    assert!(!html.contains(">pending<"), "{html}");
    assert!(html.contains("7 Days Before"), "{html}");
    let html = h.html("/cards").await;
    assert!(html.contains(">Days<"), "{html}");
}

#[tokio::test]
async fn the_entry_page_has_a_live_timer() {
    let h = Harness::new();
    let e = h.add("Launch 7/20/2026 9pm PST").await;
    let html = h.html(&format!("/entries/{}", e["id"])).await;
    assert!(
        html.contains("data-target=\"2026-07-21T04:00:00Z\""),
        "{html}"
    );
    assert!(html.contains("class=\"timer"), "{html}");
}

#[tokio::test]
async fn the_countdowns_page_has_a_live_clock() {
    let h = Harness::new();
    let html = h.html("/").await;
    let clock = &html[html.find("class=\"clock").expect("clock")..];
    let clock = &clock[..clock.find("</section>").unwrap()];
    assert!(clock.contains("data-zone=\"America/New_York\""), "{clock}");
    let text: String = clock
        .split('<')
        .map(|s| s.split_once('>').map_or(s, |(_, t)| t))
        .collect();
    let clock = text.as_str();
    assert!(
        clock.contains("10:00:00"),
        "server-rendered with seconds: {clock}"
    );
    assert!(clock.contains("Wednesday, July 8, 2026"), "{clock}");
    assert!(clock.contains("EDT"), "{clock}");
    assert!(
        clock.contains("UTC−4") || clock.contains("UTC-4"),
        "{clock}"
    );
    assert!(clock.contains("14:00:00Z"), "Zulu line: {clock}");
}

#[tokio::test]
async fn clicking_the_clock_time_or_date_copies_it() {
    let h = Harness::new();
    let html = h.html("/").await;
    assert!(
        html.contains("class=\"clock-face\" data-copy-live title=\"Click to Copy the Time\""),
        "{html}"
    );
    assert!(
        html.contains("class=\"clock-date\" data-copy-live title=\"Click to Copy the Date\""),
        "{html}"
    );
    assert!(
        html.contains("class=\"clock-mode plain small\""),
        "12/24 is its own button: {html}"
    );
}

#[tokio::test]
async fn the_clock_shows_the_next_event() {
    let h = Harness::new();
    h.add("Later 12/1/2026").await;
    let soon = h.add("Sooner 7/20/2026").await;
    let html = h.html("/").await;
    let clock = &html[html.find("class=\"clock").unwrap()..html.find("</section>").unwrap()];
    assert!(clock.contains("Next Up"), "{clock}");
    assert!(
        clock.contains(&format!("href=\"/entries/{}\"", soon["id"])),
        "{clock}"
    );
    assert!(
        clock.contains("Sooner") && !clock.contains("Later"),
        "{clock}"
    );
    // Same form app.js ticks, so nothing jumps when it starts: midnight
    // Jul 20 is 11 days 14 hours after 10:00 Jul 8.
    assert!(clock.contains(">11d 14:00:00<"), "{clock}");
}

#[tokio::test]
async fn asset_links_carry_a_content_version() {
    let h = Harness::new();
    let html = h.html("/").await;
    for asset in ["style.css", "app.js", "htmx.min.js"] {
        let link = format!("/assets/{asset}?v=");
        let at = html
            .find(&link)
            .unwrap_or_else(|| panic!("{asset}: {html}"));
        let version = &html[at + link.len()..][..12];
        assert!(
            version.chars().all(|c| c.is_ascii_hexdigit()),
            "{asset}: {version}"
        );
    }
    let (status, _) = h.page("/assets/style.css?v=000000000000").await;
    assert_eq!(status, axum::http::StatusCode::OK);
}

#[tokio::test]
async fn pages_have_an_icon() {
    let h = Harness::new();
    let html = h.html("/").await;
    for (rel, asset) in [
        ("icon", "favicon.svg"),
        ("apple-touch-icon", "apple-touch-icon.png"),
    ] {
        let link = format!("rel=\"{rel}\"");
        assert!(html.contains(&link), "{rel}: {html}");
        assert!(html.contains(&format!("/assets/{asset}?v=")), "{asset}");
    }
    for (asset, kind) in [
        ("favicon.svg", "image/svg+xml"),
        ("icon.svg", "image/svg+xml"),
        ("apple-touch-icon.png", "image/png"),
    ] {
        let res = h.get_raw(&format!("/assets/{asset}")).await;
        assert_eq!(res.status, axum::http::StatusCode::OK, "{asset}");
        assert_eq!(res.content_type.as_deref(), Some(kind), "{asset}");
    }
}

#[tokio::test]
async fn pages_load_the_keyboard_script() {
    let h = Harness::new();
    assert!(h.html("/").await.contains("/assets/app.js"));
    let (status, js) = h.page("/assets/app.js").await;
    assert_eq!(status, StatusCode::OK);
    assert!(js.contains("keydown"));
}

#[tokio::test]
async fn the_palette_lists_active_entries() {
    let h = Harness::new();
    let e = h.add("Lease end 12/1/2026").await;
    let gone = h.add("Gone 12/2/2026").await;
    h.form(&format!("/entries/{}/trash", gone["id"]), &[]).await;
    let (status, body) = h.page("/palette").await;
    assert_eq!(status, StatusCode::OK);
    let items: Value = serde_json::from_str(&body).unwrap();
    let items = items.as_array().unwrap();
    assert_eq!(items.len(), 1, "{body}");
    assert_eq!(items[0]["title"], "Lease end");
    assert_eq!(items[0]["url"], format!("/entries/{}", e["id"]));
    assert!(
        items[0]["when"].as_str().unwrap().contains("Days"),
        "{body}"
    );
}
