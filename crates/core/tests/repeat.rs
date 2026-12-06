use chrono::{NaiveDate, NaiveDateTime};
use datekit_core::repeat::{Repeat, RepeatUnit};

fn at(y: i32, m: u32, d: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, d)
        .unwrap()
        .and_hms_opt(9, 0, 0)
        .unwrap()
}

#[test]
fn repeats_parse_from_a_number_and_a_unit() {
    let r = |every, unit| Ok(Repeat { every, unit });
    assert_eq!("1y".parse(), r(1, RepeatUnit::Years));
    assert_eq!("2w".parse(), r(2, RepeatUnit::Weeks));
    assert_eq!("3mo".parse(), r(3, RepeatUnit::Months));
    assert_eq!(" 10d ".parse(), r(10, RepeatUnit::Days));
    assert_eq!("yearly".parse(), r(1, RepeatUnit::Years));
    assert_eq!("monthly".parse(), r(1, RepeatUnit::Months));
    assert_eq!("weekly".parse(), r(1, RepeatUnit::Weeks));
    assert_eq!("daily".parse(), r(1, RepeatUnit::Days));
    for bad in ["", "0w", "w", "2", "3m", "2h", "-1d", "1.5w"] {
        assert!(bad.parse::<Repeat>().is_err(), "{bad:?} should fail");
    }
}

#[test]
fn repeats_print_back_and_describe_themselves() {
    let two_weeks: Repeat = "2w".parse().unwrap();
    assert_eq!(two_weeks.to_string(), "2w");
    assert_eq!(two_weeks.describe(), "Every 2 Weeks");
    assert_eq!("1y".parse::<Repeat>().unwrap().describe(), "Every Year");
    assert_eq!("1mo".parse::<Repeat>().unwrap().describe(), "Every Month");
    assert_eq!("3d".parse::<Repeat>().unwrap().describe(), "Every 3 Days");
}

#[test]
fn the_nth_occurrence_counts_from_the_first_date() {
    let monthly: Repeat = "1mo".parse().unwrap();
    let jan31 = at(2027, 1, 31);
    assert_eq!(monthly.nth(jan31, 0), Some(jan31));
    assert_eq!(
        monthly.nth(jan31, 1),
        Some(at(2027, 2, 28)),
        "clamped to the month's end"
    );
    assert_eq!(
        monthly.nth(jan31, 2),
        Some(at(2027, 3, 31)),
        "no drift after a short month"
    );

    let fortnight: Repeat = "2w".parse().unwrap();
    assert_eq!(fortnight.nth(at(2026, 12, 4), 3), Some(at(2027, 1, 15)));

    let yearly: Repeat = "1y".parse().unwrap();
    assert_eq!(yearly.nth(at(2028, 2, 29), 1), Some(at(2029, 2, 28)));
}

#[test]
fn repeats_map_to_a_calendar_rule() {
    assert_eq!("1y".parse::<Repeat>().unwrap().rrule(), "FREQ=YEARLY");
    assert_eq!(
        "2w".parse::<Repeat>().unwrap().rrule(),
        "FREQ=WEEKLY;INTERVAL=2"
    );
    assert_eq!(
        "3mo".parse::<Repeat>().unwrap().rrule(),
        "FREQ=MONTHLY;INTERVAL=3"
    );
    assert_eq!(
        "10d".parse::<Repeat>().unwrap().rrule(),
        "FREQ=DAILY;INTERVAL=10"
    );
}
