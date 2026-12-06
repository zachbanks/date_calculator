//! The Calculator tab: plain labels, date pickers next to the typed
//! fields, and a syntax reference that can be shown and hidden.

mod common;

use common::Harness;

#[tokio::test]
async fn start_and_end_have_date_pickers() {
    let h = Harness::new();
    let html = h.html("/calculator").await;
    for name in ["start", "end"] {
        assert!(html.contains(&format!("name=\"{name}\"")), "{name}: {html}");
        assert!(
            html.contains(&format!("data-picker-for=\"{name}\"")),
            "{name} picker: {html}"
        );
    }
    assert_eq!(html.matches("type=\"date\"").count(), 2, "{html}");
}

#[tokio::test]
async fn labels_are_plain_and_the_syntax_lives_in_a_reference() {
    let h = Harness::new();
    let html = h.html("/calculator").await;
    let form = &html[html.find("<form").unwrap()..html.find("</form>").unwrap()];
    for jargon in ["yd", "+10w", "dcalc", "Blank Is"] {
        assert!(!form.contains(jargon), "{jargon} in the form: {form}");
    }
    assert!(html.contains("id=\"calc-ref\""), "{html}");
    assert!(html.contains("Syntax Reference"), "{html}");
    for example in ["tm", "+10w", "next fri", "9pm PST", "2026-12-25"] {
        assert!(html.contains(example), "reference shows {example}");
    }
}

#[tokio::test]
async fn the_result_is_laid_out_and_copies_as_plain_text() {
    let h = Harness::new();
    let html = h
        .html("/calculator/result?start=7%2F1%2F2026&end=7%2F11%2F2026&in=")
        .await;
    assert!(
        html.contains("<dt>Start</dt><dd>Wednesday, July 01, 2026</dd>"),
        "{html}"
    );
    assert!(
        html.contains("<dt>End</dt><dd>Saturday, July 11, 2026</dd>"),
        "{html}"
    );
    assert!(html.contains("class=\"calc-total\">10 Days<"), "{html}");
    assert!(html.contains("class=\"calc-sub\">10 Total Days<"), "{html}");
    let plain =
        "Start: Wednesday, July 01, 2026\nEnd:   Saturday, July 11, 2026\n10 days (10 total days)";
    assert!(html.contains(&format!("data-copy=\"{plain}\"")), "{html}");
    assert!(!html.contains("<pre"), "{html}");

    let html = h.html("/calculator/result?start=&end=9pm+PST&in=UTC").await;
    assert!(html.contains("<dt>To</dt>"), "{html}");
    assert!(html.contains("data-copy=\"From: "), "{html}");
}

#[tokio::test]
async fn picked_and_other_standard_formats_calculate() {
    let h = Harness::new();
    for end in [
        "2026-12-25",
        "2026%2F12%2F25",
        "12.25.2026",
        "Dec+25+2026",
        "25+December+2026",
    ] {
        let html = h
            .html(&format!("/calculator/result?start=&end={end}&in="))
            .await;
        assert!(html.contains("December 25, 2026"), "{end}: {html}");
    }
}
