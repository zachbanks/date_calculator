//! Shorthand times and dates: 9a, 9p, 0900, noon, tom, next year, in 2 days.

use chrono::{NaiveDate, NaiveDateTime};
use datekit_core::date_expr::{ParseContext, parse_expr};
use datekit_core::quick_add::parse_quick_add;

/// Wednesday, July 8, 2026, 10:00.
fn reference() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 7, 8)
        .unwrap()
        .and_hms_opt(10, 0, 0)
        .unwrap()
}

fn at(m: u32, d: u32, h: u32, min: u32) -> String {
    NaiveDate::from_ymd_opt(2026, m, d)
        .unwrap()
        .and_hms_opt(h, min, 0)
        .unwrap()
        .to_string()
}

/// A context that reads a bare 0900 as a time, like the countdown app.
fn times() -> ParseContext {
    ParseContext {
        bare_times: true,
        ..ParseContext::default()
    }
}

fn parse_with(input: &str, ctx: &ParseContext) -> String {
    match parse_expr(input, reference(), ctx) {
        Ok(p) => p.local.to_string(),
        Err(e) => format!("error: {e}"),
    }
}

fn parse(input: &str) -> String {
    parse_with(input, &ParseContext::default())
}

#[test]
fn short_am_and_pm_suffixes_are_times() {
    for (input, h, m) in [
        ("9a", 9, 0),
        ("9p", 21, 0),
        ("9:30p", 21, 30),
        ("9:30a", 9, 30),
        ("930p", 21, 30),
        ("930pm", 21, 30),
        ("1215a", 0, 15),
        ("9 p", 21, 0),
        ("9 a.m.", 9, 0),
        ("9p.m.", 21, 0),
        ("12p", 12, 0),
        ("noon", 12, 0),
        ("midnight", 0, 0),
    ] {
        assert_eq!(parse(input), at(7, 8, h, m), "{input}");
    }
}

#[test]
fn short_words_for_tomorrow_and_yesterday() {
    for input in ["tom", "tmr", "tmw", "tm", "tmrw", "tomorrow", "Tom"] {
        assert_eq!(parse(input), at(7, 9, 0, 0), "{input}");
    }
    for input in ["yd", "yday", "yest", "yesterday"] {
        assert_eq!(parse(input), at(7, 7, 0, 0), "{input}");
    }
}

#[test]
fn next_and_last_week_month_and_year() {
    assert_eq!(parse("next week"), at(7, 15, 0, 0));
    assert_eq!(parse("next month"), at(8, 8, 0, 0));
    assert_eq!(parse("next year"), "2027-07-08 00:00:00");
    assert_eq!(parse("last week"), at(7, 1, 0, 0));
    assert_eq!(parse("last month"), at(6, 8, 0, 0));
    assert_eq!(parse("last year"), "2025-07-08 00:00:00");
    assert_eq!(parse("next fri"), at(7, 10, 0, 0), "weekdays still work");
}

#[test]
fn in_n_units_counts_forward() {
    assert_eq!(parse("in 2 days"), at(7, 10, 0, 0));
    assert_eq!(parse("in 3 weeks"), at(7, 29, 0, 0));
    assert_eq!(parse("in 2d"), at(7, 10, 0, 0));
    assert_eq!(parse("in 90 minutes"), at(7, 8, 11, 30));
}

#[test]
fn a_date_and_a_time_go_in_either_order() {
    for (input, expected) in [
        ("tom 9a", at(7, 9, 9, 0)),
        ("tom at 9a", at(7, 9, 9, 0)),
        ("9a tom", at(7, 9, 9, 0)),
        ("9p tomorrow", at(7, 9, 21, 0)),
        ("fri 9p", at(7, 10, 21, 0)),
        ("12/25 9p", at(12, 25, 21, 0)),
        ("12/25 9 pm", at(12, 25, 21, 0)),
        ("-2d 9p", at(7, 6, 21, 0)),
        ("2d 9:30a", at(7, 10, 9, 30)),
        ("tom noon", at(7, 9, 12, 0)),
        ("next week 9a", at(7, 15, 9, 0)),
        ("9a next week", at(7, 15, 9, 0)),
        ("in 2 days 9p", at(7, 10, 21, 0)),
    ] {
        assert_eq!(parse(input), expected, "{input}");
    }
}

#[test]
fn bare_24_hour_times_need_the_times_setting() {
    // dcalc keeps reading a bare 4-digit number as a year.
    assert_eq!(parse("1998"), "1998-01-01 00:00:00");
    assert_eq!(
        parse("tom 0900"),
        at(7, 9, 9, 0),
        "after a keyword it was always a time"
    );

    let ctx = times();
    for (input, expected) in [
        ("0900", at(7, 8, 9, 0)),
        ("2100", at(7, 8, 21, 0)),
        ("930", at(7, 8, 9, 30)),
        ("1530", at(7, 8, 15, 30)),
        ("tom 0900", at(7, 9, 9, 0)),
        ("0900 tom", at(7, 9, 9, 0)),
        ("12/25 2100", at(12, 25, 21, 0)),
        ("12/25 0930", at(12, 25, 9, 30)),
        ("fri 1700", at(7, 10, 17, 0)),
    ] {
        assert_eq!(parse_with(input, &ctx), expected, "{input}");
    }
    // A number that reads as a nearby year is still a year.
    assert_eq!(parse_with("2030", &ctx), "2030-01-01 00:00:00");
    assert_eq!(parse_with("12/25 2027", &ctx), "2027-12-25 00:00:00");
}

#[test]
fn quick_add_finds_shorthand_dates_and_times() {
    let ctx = times();
    for (line, title, expected) in [
        ("Dentist tom 9a", "Dentist", at(7, 9, 9, 0)),
        ("Dentist 9a tom", "Dentist", at(7, 9, 9, 0)),
        ("Standup 0900", "Standup", at(7, 8, 9, 0)),
        ("Dinner fri 7p", "Dinner", at(7, 10, 19, 0)),
        (
            "Boeing 737 delivery 12/25",
            "Boeing 737 delivery",
            at(12, 25, 0, 0),
        ),
        (
            "Renew lease next year",
            "Renew lease",
            "2027-07-08 00:00:00".into(),
        ),
        ("Call back in 2 days", "Call back", at(7, 10, 0, 0)),
    ] {
        let q = parse_quick_add(line, reference(), &ctx).unwrap();
        assert_eq!(
            (q.title.as_str(), q.target.local.to_string()),
            (title, expected),
            "{line}"
        );
    }
}
