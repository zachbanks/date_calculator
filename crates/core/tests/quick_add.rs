//! The quick-add line parser through the public API.

use chrono::{NaiveDate, NaiveDateTime};
use datekit_core::alert::parse_offsets;
use datekit_core::date_expr::ParseContext;
use datekit_core::quick_add::{QuickAddError, parse_quick_add};

fn reference() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 7, 8)
        .unwrap()
        .and_hms_opt(10, 0, 0)
        .unwrap()
}

fn parse(line: &str) -> Result<datekit_core::quick_add::QuickAdd, QuickAddError> {
    parse_quick_add(line, reference(), &ParseContext::default())
}

#[test]
fn title_and_date_with_glued_offset() {
    let q = parse("Dentist recall 11/24/2026+90d").unwrap();
    assert_eq!(q.title, "Dentist recall");
    assert_eq!(q.date_text, "11/24/2026+90d");
    assert_eq!(q.target.local.to_string(), "2027-02-22 00:00:00");
    assert!(!q.target.has_time);
    assert_eq!(q.offsets, None);
    assert_eq!(q.template, None);
}

#[test]
fn longest_valid_date_expression_at_the_end_wins() {
    let q = parse("Call mom next fri at 2pm").unwrap();
    assert_eq!(q.title, "Call mom");
    assert_eq!(q.date_text, "next fri at 2pm");
    assert_eq!(q.target.local.to_string(), "2026-07-10 14:00:00");
    assert!(q.target.has_time);
}

#[test]
fn zoned_times_are_kept() {
    let q = parse("Launch stream 7/20 9pm PST").unwrap();
    assert_eq!(q.title, "Launch stream");
    assert_eq!(q.target.zone.unwrap().label(), "PST");
}

#[test]
fn alert_offsets_and_template_options() {
    let q = parse("Passport renewal 3/1/2027 @90d,30d #renewal").unwrap();
    assert_eq!(q.title, "Passport renewal");
    assert_eq!(q.date_text, "3/1/2027");
    assert_eq!(q.offsets, Some(parse_offsets("90d,30d,0").unwrap()));
    assert_eq!(q.template.as_deref(), Some("renewal"));
}

#[test]
fn a_star_option_sets_the_repeat() {
    use datekit_core::repeat::Repeat;
    let q = parse("Rent 1/1/2027 *1mo @3d").unwrap();
    assert_eq!(q.title, "Rent");
    assert_eq!(q.date_text, "1/1/2027");
    assert_eq!(q.repeat, Some("1mo".parse::<Repeat>().unwrap()));
    let q = parse("Trash night fri 7pm *weekly #event").unwrap();
    assert_eq!(q.repeat, Some("1w".parse::<Repeat>().unwrap()));
    assert_eq!(parse("Dentist 3/14/2027").unwrap().repeat, None);
    assert!(matches!(
        parse("Rent 1/1/2027 *3m"),
        Err(QuickAddError::BadRepeat(_))
    ));
    assert!(
        parse("Rent 1/1/2027 *3m")
            .unwrap_err()
            .to_string()
            .contains("2w, 3mo, 1y")
    );
}

#[test]
fn a_slash_option_puts_the_entry_in_a_group() {
    let q = parse("Oil change 8/1/2027 /Car *6mo").unwrap();
    assert_eq!(q.title, "Oil change");
    assert_eq!(q.date_text, "8/1/2027");
    assert_eq!(q.group.as_deref(), Some("Car"));
    assert_eq!(parse("Dentist 3/14/2027").unwrap().group, None);
    assert_eq!(
        parse("Rent 1/1/2027 /").unwrap_err(),
        QuickAddError::BadGroup
    );
    assert_eq!(
        parse("Rent 1/1/2027 /a.b").unwrap_err(),
        QuickAddError::BadGroup
    );
}

#[test]
fn at_connector_is_still_a_time_not_an_option() {
    let q = parse("Standup td @ 9am @15m").unwrap();
    assert_eq!(q.title, "Standup");
    assert_eq!(q.date_text, "td @ 9am");
    assert_eq!(q.offsets, Some(parse_offsets("15m,0").unwrap()));
}

#[test]
fn semicolon_forces_the_title_split() {
    // Without ";", "2 12/1" would be read as part of the date.
    let q = parse("Season 2; 12/1").unwrap();
    assert_eq!(q.title, "Season 2");
    assert_eq!(q.date_text, "12/1");
    assert_eq!(q.target.local.to_string(), "2026-12-01 00:00:00");
}

#[test]
fn unparseable_date_is_an_error() {
    assert!(matches!(
        parse("Dentist recall someday"),
        Err(QuickAddError::NoDate(_))
    ));
    assert!(matches!(
        parse("Thing; not a date"),
        Err(QuickAddError::BadDate { .. })
    ));
}

#[test]
fn missing_title_is_an_error() {
    assert_eq!(parse("11/24/2026"), Err(QuickAddError::NoTitle));
    assert_eq!(parse("; 11/24/2026"), Err(QuickAddError::NoTitle));
}

#[test]
fn bad_offsets_or_template_are_errors() {
    assert!(matches!(
        parse("Thing 12/1 @30x"),
        Err(QuickAddError::BadOffsets(_))
    ));
    assert_eq!(parse("Thing 12/1 #"), Err(QuickAddError::BadTemplate));
}

#[test]
fn zone_errors_are_reported_not_swallowed() {
    assert!(matches!(
        parse("Launch 9pm XST"),
        Err(QuickAddError::BadDate { .. })
    ));
}

#[test]
fn the_day_of_alert_is_implied_unless_skipped() {
    let q = parse("Trash day 12/9 @1d,!0").unwrap();
    assert_eq!(q.offsets, Some(parse_offsets("1d").unwrap()));
    assert_eq!(parse("Trash day 12/9").unwrap().offsets, None);
}
