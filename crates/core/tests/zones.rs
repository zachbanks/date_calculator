//! Time zone input through the public parsing API.

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use chrono_tz::Tz;
use datekit_core::date_expr::{
    DateExprError, ParseContext, choose_split, parse_expr, split_conversion,
};
use datekit_core::zone::ZoneTable;

fn reference() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 7, 8)
        .unwrap()
        .and_hms_opt(10, 0, 0)
        .unwrap()
}

fn utc(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<Utc> {
    NaiveDate::from_ymd_opt(y, m, d)
        .unwrap()
        .and_hms_opt(h, min, 0)
        .unwrap()
        .and_utc()
}

fn instant(input: &str) -> DateTime<Utc> {
    parse_expr(input, reference(), &ParseContext::default())
        .unwrap()
        .instant(Tz::America__New_York)
        .unwrap()
}

fn error(input: &str) -> DateExprError {
    parse_expr(input, reference(), &ParseContext::default()).unwrap_err()
}

#[test]
fn abbreviation_after_a_time_follows_daylight_saving() {
    // July 8 is in PDT (UTC-7), even though PST was written.
    assert_eq!(instant("9pm PST"), utc(2026, 7, 9, 4, 0));
    assert_eq!(instant("12/10 @ 9pm PST"), utc(2026, 12, 11, 5, 0));
}

#[test]
fn iana_names_and_raw_offsets_work_in_any_expression() {
    assert_eq!(
        instant("td @ 1400 America/Los_Angeles"),
        utc(2026, 7, 8, 21, 0)
    );
    assert_eq!(instant("tm 0900 UTC"), utc(2026, 7, 9, 9, 0));
    assert_eq!(instant("9pm UTC-8 +1d"), utc(2026, 7, 10, 5, 0));
    assert_eq!(instant("12/10T1234 Asia/Tokyo"), utc(2026, 12, 10, 3, 34));
}

#[test]
fn zone_is_kept_as_written_for_display_and_re_editing() {
    let parsed = parse_expr("9pm pst", reference(), &ParseContext::default()).unwrap();
    assert_eq!(parsed.zone.unwrap().label(), "PST");
    assert!(parsed.has_time);
    assert_eq!(parsed.local.to_string(), "2026-07-08 21:00:00");
}

#[test]
fn zoned_times_convert_to_the_home_zone() {
    let parsed = parse_expr("9pm PST", reference(), &ParseContext::default()).unwrap();
    assert_eq!(
        parsed.in_home(Tz::America__New_York).unwrap().to_string(),
        "2026-07-09 00:00:00"
    );
}

#[test]
fn date_only_values_stay_the_same_calendar_date_in_any_home_zone() {
    let parsed = parse_expr("2/22/2027", reference(), &ParseContext::default()).unwrap();
    assert!(!parsed.has_time);
    assert_eq!(parsed.zone, None);
    for home in [
        Tz::America__New_York,
        Tz::Asia__Tokyo,
        Tz::Pacific__Honolulu,
    ] {
        assert_eq!(
            parsed.in_home(home).unwrap().to_string(),
            "2027-02-22 00:00:00"
        );
    }
}

#[test]
fn daylight_saving_is_right_on_both_sides_of_a_change() {
    // US fall back is Nov 1, 2026: EDT (UTC-4) before, EST (UTC-5) after.
    assert_eq!(instant("10/31 @ 0930 ET"), utc(2026, 10, 31, 13, 30));
    assert_eq!(instant("11/2 @ 0930 ET"), utc(2026, 11, 2, 14, 30));
}

#[test]
fn unknown_zone_is_an_error_not_a_guess() {
    assert_eq!(error("9pm XST"), DateExprError::UnknownZone("XST".into()));
    assert_eq!(
        error("9pm America/Nowhere"),
        DateExprError::UnknownZone("America/Nowhere".into())
    );
}

#[test]
fn zone_without_a_time_is_an_error() {
    assert_eq!(
        error("12/25 PST"),
        DateExprError::ZoneWithoutTime("PST".into())
    );
    assert_eq!(
        error("td UTC"),
        DateExprError::ZoneWithoutTime("UTC".into())
    );
}

#[test]
fn time_skipped_by_daylight_saving_is_an_error_in_a_written_zone() {
    assert!(matches!(
        error("3/8/2026 @ 0230 ET"),
        DateExprError::NonexistentTime(_)
    ));
}

#[test]
fn abbreviation_overrides_apply() {
    let mut ctx = ParseContext::default();
    ctx.zones.insert("IST", Tz::Asia__Jerusalem);
    let parsed = parse_expr("9pm IST", reference(), &ctx).unwrap();
    assert_eq!(
        parsed.instant(Tz::UTC).unwrap(),
        // Israel Daylight Time is UTC+3.
        utc(2026, 7, 8, 18, 0)
    );
}

#[test]
fn word_splitting_understands_zones() {
    let tokens: Vec<String> = ["yd", "1600", "PST", "td", "2300"]
        .map(String::from)
        .to_vec();
    assert_eq!(
        choose_split(&tokens, reference(), &ParseContext::default()),
        ("yd 1600 PST".to_string(), "td 2300".to_string())
    );
}

#[test]
fn in_zone_suffix_splits_off_as_a_conversion_target() {
    let zones = ZoneTable::default();
    let words: Vec<String> = ["now", "in", "Asia/Tokyo"].map(String::from).to_vec();
    let (rest, target) = split_conversion(&words, &zones).unwrap();
    assert_eq!(rest, &words[..1]);
    assert_eq!(target.unwrap().label(), "Asia/Tokyo");

    let plain: Vec<String> = ["today", "wed"].map(String::from).to_vec();
    assert_eq!(
        split_conversion(&plain, &zones).unwrap(),
        (&plain[..], None)
    );

    let unknown: Vec<String> = ["now", "in", "Mars"].map(String::from).to_vec();
    assert_eq!(
        split_conversion(&unknown, &zones).unwrap_err(),
        DateExprError::UnknownZone("Mars".into())
    );
}
