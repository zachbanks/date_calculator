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
