//! Alert offsets and alert fire-time math through the public API.

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use chrono_tz::Tz;
use datekit_core::alert::{
    AlertOffset, OffsetUnit, fire_time, format_alert_list, parse_alert_list, parse_offsets,
};
use datekit_core::date_expr::{ParseContext, ParsedExpr, parse_expr};

const HOME: Tz = Tz::America__New_York;

fn nine_am() -> NaiveTime {
    NaiveTime::from_hms_opt(9, 0, 0).unwrap()
}

fn reference() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 7, 8)
        .unwrap()
        .and_hms_opt(10, 0, 0)
        .unwrap()
}

fn target(expr: &str) -> ParsedExpr {
    parse_expr(expr, reference(), &ParseContext::default()).unwrap()
}

fn utc(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<Utc> {
    NaiveDate::from_ymd_opt(y, m, d)
        .unwrap()
        .and_hms_opt(h, min, 0)
        .unwrap()
        .and_utc()
}

fn fire(expr: &str, offset: &str) -> DateTime<Utc> {
    let offset: AlertOffset = offset.parse().unwrap();
    fire_time(&target(expr), offset, HOME, nine_am())
}

#[test]
fn offsets_parse_every_unit_and_zero() {
    assert_eq!(
        parse_offsets("30m, 2h,1d,1w,1mo,1y,0").unwrap(),
        vec![
            AlertOffset::new(1, OffsetUnit::Years),
            AlertOffset::new(1, OffsetUnit::Months),
            AlertOffset::new(1, OffsetUnit::Weeks),
            AlertOffset::new(1, OffsetUnit::Days),
            AlertOffset::new(2, OffsetUnit::Hours),
            AlertOffset::new(30, OffsetUnit::Minutes),
            AlertOffset::ZERO,
        ]
    );
}

#[test]
fn offsets_round_trip_through_text() {
    for text in ["30m", "2h", "7d", "1w", "3mo", "1y", "0"] {
        assert_eq!(text.parse::<AlertOffset>().unwrap().to_string(), text);
    }
}

#[test]
fn bad_offsets_are_errors() {
    for text in ["", "30", "5x", "d", "-1d", "1.5d", "1m0", "30d,,7d"] {
        assert!(parse_offsets(text).is_err(), "{text}");
    }
}

#[test]
fn duplicate_offsets_are_dropped_and_longest_lead_comes_first() {
    assert_eq!(
        parse_offsets("1d,30d,7d,1d,0").unwrap(),
        parse_offsets("30d,7d,1d,0").unwrap()
    );
}

#[test]
fn date_only_targets_fire_at_the_alert_time_in_the_home_zone() {
    // Nov 24 2026 is EST (UTC-5): 9:00 AM local is 14:00 UTC.
    assert_eq!(fire("11/24/2026", "0"), utc(2026, 11, 24, 14, 0));
    assert_eq!(fire("11/24/2026", "7d"), utc(2026, 11, 17, 14, 0));
    // Oct 25 is still EDT (UTC-4): 9:00 AM is 13:00 UTC.
    assert_eq!(fire("11/24/2026", "30d"), utc(2026, 10, 25, 13, 0));
}

#[test]
fn alert_time_is_configurable() {
    let offset: AlertOffset = "1d".parse().unwrap();
    let noon = NaiveTime::from_hms_opt(12, 0, 0).unwrap();
    assert_eq!(
        fire_time(&target("11/24/2026"), offset, HOME, noon),
        utc(2026, 11, 23, 17, 0)
    );
}

#[test]
fn month_and_year_offsets_follow_the_calendar() {
    assert_eq!(fire("3/31/2027", "1mo"), utc(2027, 2, 28, 14, 0));
    assert_eq!(fire("2/29/2028", "1y"), utc(2027, 2, 28, 14, 0));
}

#[test]
fn timed_targets_fire_at_the_exact_offset() {
    // 6 PM EDT = 22:00 UTC.
    assert_eq!(fire("7/20/2026 @ 6pm", "2h"), utc(2026, 7, 20, 20, 0));
    assert_eq!(fire("7/20/2026 @ 6pm", "30m"), utc(2026, 7, 20, 21, 30));
    assert_eq!(fire("7/20/2026 @ 6pm", "0"), utc(2026, 7, 20, 22, 0));
}

#[test]
fn zoned_targets_fire_relative_to_their_own_zone() {
    // 9 PM PDT = 04:00 UTC next day; 1 day before keeps 9 PM PDT.
    assert_eq!(fire("7/20/2026 @ 9pm PST", "1d"), utc(2026, 7, 20, 4, 0));
    assert_eq!(fire("7/20/2026 @ 9pm PST", "1h"), utc(2026, 7, 21, 3, 0));
}

#[test]
fn day_offsets_keep_wall_clock_time_across_daylight_saving() {
    // Target Nov 3 2026 9:00 AM EST (14:00 UTC). Seven days before is
    // Oct 27, still EDT, so 9:00 AM there is 13:00 UTC.
    assert_eq!(fire("11/3/2026 @ 9am", "7d"), utc(2026, 10, 27, 13, 0));
    // Date-only alerts at 9:00 AM on both sides of the spring change.
    assert_eq!(fire("3/9/2026", "1d"), utc(2026, 3, 8, 13, 0));
    assert_eq!(fire("3/9/2026", "2d"), utc(2026, 3, 7, 14, 0));
}

#[test]
fn hour_offsets_are_exact_elapsed_time_across_daylight_saving() {
    // 3:30 AM EDT on Mar 8 2026 is 07:30 UTC; 2h earlier is 05:30 UTC
    // (12:30 AM EST), not 1:30 AM wall-clock.
    assert_eq!(fire("3/8/2026 @ 0330", "2h"), utc(2026, 3, 8, 5, 30));
}

#[test]
fn an_alert_list_always_includes_the_day_of_alert() {
    assert_eq!(
        parse_alert_list("7d, 1d").unwrap(),
        parse_offsets("7d,1d,0").unwrap()
    );
    assert_eq!(parse_alert_list("0d").unwrap(), vec![AlertOffset::ZERO]);
    assert_eq!(parse_alert_list("").unwrap(), vec![AlertOffset::ZERO]);
}

#[test]
fn bang_zero_skips_the_day_of_alert() {
    assert_eq!(
        parse_alert_list("7d,!0").unwrap(),
        parse_offsets("7d").unwrap()
    );
    assert_eq!(parse_alert_list("!0").unwrap(), Vec::<AlertOffset>::new());
    assert!(parse_alert_list("7d,!3d").is_err());
}

#[test]
fn an_alert_list_formats_without_the_implied_day_of() {
    for text in ["30d,7d", "30d,7d,!0", "!0", ""] {
        let offsets = parse_alert_list(text).unwrap();
        assert_eq!(
            parse_alert_list(&format_alert_list(&offsets)).unwrap(),
            offsets
        );
    }
    assert_eq!(
        format_alert_list(&parse_offsets("30d,7d,0").unwrap()),
        "30d,7d"
    );
    assert_eq!(format_alert_list(&parse_offsets("30d").unwrap()), "30d,!0");
    assert_eq!(format_alert_list(&[]), "!0");
}
