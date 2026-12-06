//! Unit tests for the date expression parser.

use super::*;

/// Fixed reference date-time (at midnight) used throughout these
/// tests so results are deterministic regardless of when the test
/// suite runs. Midnight means "now" behaves just like "today" here;
/// see `reference_with_time` for tests of "now"'s time-carrying
/// behavior specifically.
fn reference() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 7, 8)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap()
}

/// A reference with a distinct, non-midnight time of day, for testing
/// that bare "now" carries it through while "today" still doesn't.
fn reference_with_time() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 7, 8)
        .unwrap()
        .and_hms_opt(9, 15, 0)
        .unwrap()
}

/// Expected result helper: a date at midnight, since `parse_date_expr`
/// returns a `NaiveDateTime`.
fn d(y: i32, m: u32, day: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, day)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap()
}

/// Expected result helper for a date plus a time of day.
fn dt(y: i32, m: u32, day: u32, hour: u32, minute: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, day)
        .unwrap()
        .and_hms_opt(hour, minute, 0)
        .unwrap()
}

#[test]
fn keyword_today() {
    assert_eq!(
        parse_date_expr("today", reference()).unwrap(),
        d(2026, 7, 8)
    );
    assert_eq!(
        parse_date_expr("Today", reference()).unwrap(),
        d(2026, 7, 8)
    );
    assert_eq!(parse_date_expr("now", reference()).unwrap(), d(2026, 7, 8));
}

#[test]
fn bare_now_carries_references_actual_time_of_day() {
    // Unlike "today" (and every other keyword), bare "now" with no
    // explicit time attached picks up the reference's actual time of
    // day rather than defaulting to midnight.
    assert_eq!(
        parse_date_expr("now", reference_with_time()).unwrap(),
        reference_with_time()
    );
    assert_eq!(
        parse_date_expr("today", reference_with_time()).unwrap(),
        d(2026, 7, 8)
    );
}

#[test]
fn now_with_explicit_time_uses_the_given_time_not_the_actual_one() {
    assert_eq!(
        parse_date_expr("now at 3pm", reference_with_time()).unwrap(),
        dt(2026, 7, 8, 15, 0)
    );
}

#[test]
fn now_combines_with_offsets_using_its_actual_time() {
    assert_eq!(
        parse_date_expr("now plus 2 days", reference_with_time()).unwrap(),
        dt(2026, 7, 10, 9, 15)
    );
}

#[test]
fn keyword_yesterday_and_tomorrow() {
    assert_eq!(
        parse_date_expr("yesterday", reference()).unwrap(),
        d(2026, 7, 7)
    );
    assert_eq!(
        parse_date_expr("tomorrow", reference()).unwrap(),
        d(2026, 7, 9)
    );
}

// --- Day-of-week keywords ---
// reference() = 2026-07-08, a Wednesday.

#[test]
fn bare_weekday_means_next_occurrence_even_when_today_matches() {
    // Today is Wednesday; bare "wed" still means the *next* one, not
    // today (7 days out), per spec.
    assert_eq!(parse_date_expr("wed", reference()).unwrap(), d(2026, 7, 15));
    assert_eq!(
        parse_date_expr("wednesday", reference()).unwrap(),
        d(2026, 7, 15)
    );
}

#[test]
fn bare_weekday_nearest_future_occurrence_for_other_days() {
    assert_eq!(parse_date_expr("fri", reference()).unwrap(), d(2026, 7, 10));
    assert_eq!(parse_date_expr("mon", reference()).unwrap(), d(2026, 7, 13));
    assert_eq!(parse_date_expr("sun", reference()).unwrap(), d(2026, 7, 12));
}

#[test]
fn next_weekday_explicit_modifier() {
    assert_eq!(
        parse_date_expr("next wed", reference()).unwrap(),
        d(2026, 7, 15)
    );
    assert_eq!(
        parse_date_expr("next fri", reference()).unwrap(),
        d(2026, 7, 10)
    );
}

#[test]
fn prev_previous_last_are_equivalent_modifiers() {
    assert_eq!(
        parse_date_expr("prev wed", reference()).unwrap(),
        d(2026, 7, 1)
    );
    assert_eq!(
        parse_date_expr("previous wed", reference()).unwrap(),
        d(2026, 7, 1)
    );
    assert_eq!(
        parse_date_expr("last wed", reference()).unwrap(),
        d(2026, 7, 1)
    );
    assert_eq!(
        parse_date_expr("last fri", reference()).unwrap(),
        d(2026, 7, 3)
    );
}

#[test]
fn weekday_single_letter_and_alternate_abbreviations() {
    assert_eq!(parse_date_expr("m", reference()).unwrap(), d(2026, 7, 13)); // Monday
    assert_eq!(parse_date_expr("t", reference()).unwrap(), d(2026, 7, 14)); // Tuesday
    assert_eq!(parse_date_expr("w", reference()).unwrap(), d(2026, 7, 15)); // Wednesday
    assert_eq!(parse_date_expr("r", reference()).unwrap(), d(2026, 7, 9)); // Thursday
    assert_eq!(parse_date_expr("f", reference()).unwrap(), d(2026, 7, 10)); // Friday
    assert_eq!(parse_date_expr("sa", reference()).unwrap(), d(2026, 7, 11)); // Saturday
    assert_eq!(parse_date_expr("su", reference()).unwrap(), d(2026, 7, 12)); // Sunday
    assert_eq!(
        parse_date_expr("tues", reference()).unwrap(),
        d(2026, 7, 14)
    );
    assert_eq!(parse_date_expr("thu", reference()).unwrap(), d(2026, 7, 9));
    assert_eq!(
        parse_date_expr("thurs", reference()).unwrap(),
        d(2026, 7, 9)
    );
}

#[test]
fn weekday_combines_with_explicit_time_via_at_connector() {
    assert_eq!(
        parse_date_expr("wed at 3pm", reference()).unwrap(),
        dt(2026, 7, 15, 15, 0)
    );
    assert_eq!(
        parse_date_expr("next fri @ 1400", reference()).unwrap(),
        dt(2026, 7, 10, 14, 0)
    );
}

#[test]
fn weekday_combines_with_implicit_bare_time_no_connector() {
    // Same convenience as "yd 1600"/"td 2300": a single weekday token
    // followed directly by a bare time, no "at"/"@" needed.
    assert_eq!(
        parse_date_expr("wed 1500", reference()).unwrap(),
        dt(2026, 7, 15, 15, 0)
    );
}

#[test]
fn weekday_combines_with_offsets() {
    assert_eq!(
        parse_date_expr("next wed plus 1 week", reference()).unwrap(),
        d(2026, 7, 22)
    );
    assert_eq!(
        parse_date_expr("wed @ 2pm + 2 hours", reference()).unwrap(),
        dt(2026, 7, 15, 16, 0)
    );
}

#[test]
fn modifier_plus_weekday_plus_bare_time_needs_no_connector() {
    // "last tue 1500": the shape choose_split relies on to correctly
    // split "today last tue 1500" into ("today", "last tue 1500").
    assert_eq!(
        parse_date_expr("last tue 1500", reference()).unwrap(),
        dt(2026, 7, 7, 15, 0)
    );
}

#[test]
fn military_time_attaches_to_an_absolute_date_with_no_connector() {
    // "12/17 2023hrs": the exact reported bug. "2023hrs" is
    // unambiguously a time (the hrs marker rules out any date
    // reading), so it splits off even though "12/17" isn't a simple
    // keyword/weekday base — unlike bare "1500" after an absolute
    // date, which stays ambiguous and needs "at"/"@".
    assert_eq!(
        parse_date_expr("12/17 2023hrs", reference()).unwrap(),
        dt(2026, 12, 17, 20, 23)
    );
    assert_eq!(
        parse_date_expr("12/17 800hrs", reference()).unwrap(),
        dt(2026, 12, 17, 8, 0)
    );
}

#[test]
fn military_time_alone_implies_today() {
    assert_eq!(
        parse_date_expr("2023hrs", reference()).unwrap(),
        dt(2026, 7, 8, 20, 23)
    );
}

#[test]
fn signed_or_short_hour_compact_offsets_are_unaffected_by_military_time() {
    // A leading sign is explicit intent to offset, regardless of
    // digit shape; and a short hour count never looks like a valid
    // clock time in the first place.
    assert_eq!(
        parse_date_expr("today +2023h", reference()).unwrap(),
        dt(2026, 9, 30, 7, 0)
    );
    assert_eq!(
        parse_date_expr("today +2h", reference()).unwrap(),
        dt(2026, 7, 8, 2, 0)
    );
    assert_eq!(
        parse_date_expr("today +24h", reference()).unwrap(),
        d(2026, 7, 9)
    );
}

#[test]
fn builtin_short_aliases() {
    assert_eq!(parse_date_expr("td", reference()).unwrap(), d(2026, 7, 8));
    assert_eq!(parse_date_expr("yd", reference()).unwrap(), d(2026, 7, 7));
    assert_eq!(parse_date_expr("yest", reference()).unwrap(), d(2026, 7, 7));
    assert_eq!(parse_date_expr("tm", reference()).unwrap(), d(2026, 7, 9));
    assert_eq!(parse_date_expr("tmrw", reference()).unwrap(), d(2026, 7, 9));
}

#[test]
fn short_aliases_combine_with_offsets() {
    assert_eq!(
        parse_date_expr("td +2w", reference()).unwrap(),
        d(2026, 7, 22)
    );
}

#[test]
fn user_defined_alias_is_recognized() {
    let mut aliases = KeywordAliases::default();
    aliases.insert("2moro", RelativeDay::Tomorrow);
    assert_eq!(
        parse_date_expr_with_aliases("2moro", reference(), &aliases).unwrap(),
        d(2026, 7, 9)
    );
}

#[test]
fn user_alias_can_override_a_builtin() {
    let mut aliases = KeywordAliases::default();
    // Repoint "tm" from tomorrow to today.
    aliases.insert("tm", RelativeDay::Today);
    assert_eq!(
        parse_date_expr_with_aliases("tm", reference(), &aliases).unwrap(),
        d(2026, 7, 8)
    );
}

#[test]
fn empty_expression_defaults_to_reference() {
    assert_eq!(parse_date_expr("", reference()).unwrap(), d(2026, 7, 8));
    assert_eq!(parse_date_expr("   ", reference()).unwrap(), d(2026, 7, 8));
}

#[test]
fn absolute_iso_date() {
    assert_eq!(
        parse_date_expr("2026-01-01", reference()).unwrap(),
        d(2026, 1, 1)
    );
}

#[test]
fn absolute_date_missing_year_uses_reference_year() {
    assert_eq!(
        parse_date_expr("03/05", reference()).unwrap(),
        d(2026, 3, 5)
    );
    assert_eq!(
        parse_date_expr("March 5", reference()).unwrap(),
        d(2026, 3, 5)
    );
    assert_eq!(
        parse_date_expr("5 March", reference()).unwrap(),
        d(2026, 3, 5)
    );
}

#[test]
fn absolute_date_with_explicit_year() {
    assert_eq!(
        parse_date_expr("March 5, 2020", reference()).unwrap(),
        d(2020, 3, 5)
    );
    assert_eq!(
        parse_date_expr("07/08/2020", reference()).unwrap(),
        d(2020, 7, 8)
    );
}

#[test]
fn two_digit_year_is_windowed_not_taken_literally() {
    // 00-68 -> 2000-2068
    assert_eq!(
        parse_date_expr("4/1/28", reference()).unwrap(),
        d(2028, 4, 1)
    );
    assert_eq!(
        parse_date_expr("July 8, 05", reference()).unwrap(),
        d(2005, 7, 8)
    );
    // 69-99 -> 1969-1999
    assert_eq!(
        parse_date_expr("07/08/99", reference()).unwrap(),
        d(1999, 7, 8)
    );
}

#[test]
fn bare_year_defaults_to_january_first() {
    assert_eq!(parse_date_expr("1998", reference()).unwrap(), d(1998, 1, 1));
    // Still windowed like any other short year.
    assert_eq!(parse_date_expr("28", reference()).unwrap(), d(2028, 1, 1));
    assert_eq!(parse_date_expr("99", reference()).unwrap(), d(1999, 1, 1));
}

#[test]
fn year_and_month_defaults_day_to_first() {
    assert_eq!(
        parse_date_expr("2028-04", reference()).unwrap(),
        d(2028, 4, 1)
    );
    assert_eq!(
        parse_date_expr("04/2028", reference()).unwrap(),
        d(2028, 4, 1)
    );
    assert_eq!(
        parse_date_expr("04-2028", reference()).unwrap(),
        d(2028, 4, 1)
    );
    assert_eq!(
        parse_date_expr("April 2028", reference()).unwrap(),
        d(2028, 4, 1)
    );
    assert_eq!(
        parse_date_expr("Apr 2028", reference()).unwrap(),
        d(2028, 4, 1)
    );
}

#[test]
fn bare_year_combines_with_offsets() {
    assert_eq!(
        parse_date_expr("1998 plus 1 month", reference()).unwrap(),
        d(1998, 2, 1)
    );
}

#[test]
fn numeric_offset_with_symbol() {
    assert_eq!(
        parse_date_expr("today +2 weeks", reference()).unwrap(),
        d(2026, 7, 22)
    );
    assert_eq!(
        parse_date_expr("today -10 days", reference()).unwrap(),
        d(2026, 6, 28)
    );
}

#[test]
fn compact_shorthand_offset() {
    assert_eq!(
        parse_date_expr("today +2w", reference()).unwrap(),
        d(2026, 7, 22)
    );
    assert_eq!(
        parse_date_expr("today -2d", reference()).unwrap(),
        d(2026, 7, 6)
    );
    assert_eq!(
        parse_date_expr("today 1m", reference()).unwrap(),
        d(2026, 8, 8)
    );
    assert_eq!(
        parse_date_expr("today 1y", reference()).unwrap(),
        d(2027, 7, 8)
    );
    assert_eq!(
        parse_date_expr("today 2w ago", reference()).unwrap(),
        d(2026, 6, 24)
    );
    assert_eq!(
        parse_date_expr("today minus 2w", reference()).unwrap(),
        d(2026, 6, 24)
    );
    assert_eq!(
        parse_date_expr("td -21y", reference()).unwrap(),
        d(2005, 7, 8)
    );
}

#[test]
fn worded_offset_plus_minus() {
    assert_eq!(
        parse_date_expr("today plus two weeks", reference()).unwrap(),
        d(2026, 7, 22)
    );
    assert_eq!(
        parse_date_expr("today minus three months", reference()).unwrap(),
        d(2026, 4, 8)
    );
    assert_eq!(
        parse_date_expr("plus two days today", reference()).unwrap(),
        d(2026, 7, 10)
    );
}

#[test]
fn abbreviated_unit_words() {
    assert_eq!(
        parse_date_expr("today -21 yrs", reference()).unwrap(),
        d(2005, 7, 8)
    );
    assert_eq!(
        parse_date_expr("today minus 21 yr", reference()).unwrap(),
        d(2005, 7, 8)
    );
    assert_eq!(
        parse_date_expr("today +2 wks", reference()).unwrap(),
        d(2026, 7, 22)
    );
    assert_eq!(
        parse_date_expr("today +2 wk", reference()).unwrap(),
        d(2026, 7, 22)
    );
    assert_eq!(
        parse_date_expr("today +1 mos", reference()).unwrap(),
        d(2026, 8, 8)
    );
    assert_eq!(
        parse_date_expr("today +1 mo", reference()).unwrap(),
        d(2026, 8, 8)
    );
}

#[test]
fn compact_shorthand_with_multi_letter_unit() {
    assert_eq!(
        parse_date_expr("td -21yrs", reference()).unwrap(),
        d(2005, 7, 8)
    );
    assert_eq!(
        parse_date_expr("td +2wks", reference()).unwrap(),
        d(2026, 7, 22)
    );
    assert_eq!(
        parse_date_expr("td +1mos", reference()).unwrap(),
        d(2026, 8, 8)
    );
}

#[test]
fn standalone_plus_minus_symbol_as_separate_token() {
    // "-" / "+" as their own whitespace-separated token, distinct
    // from a sign embedded in the number itself or the compact
    // glued-token form.
    assert_eq!(
        parse_date_expr("td - 21 years", reference()).unwrap(),
        d(2005, 7, 8)
    );
    assert_eq!(
        parse_date_expr("td + 21 years", reference()).unwrap(),
        d(2047, 7, 8)
    );
}

#[test]
fn offset_with_ago_suffix() {
    assert_eq!(
        parse_date_expr("2 weeks ago", reference()).unwrap(),
        d(2026, 6, 24)
    );
    assert_eq!(
        parse_date_expr("three months ago", reference()).unwrap(),
        d(2026, 4, 8)
    );
}

#[test]
fn compound_number_words() {
    assert_eq!(
        parse_date_expr("today plus twenty one days", reference()).unwrap(),
        d(2026, 7, 29)
    );
    assert_eq!(
        parse_date_expr("today plus twenty-one days", reference()).unwrap(),
        d(2026, 7, 29)
    );
}

#[test]
fn multiple_offsets_apply_in_order() {
    assert_eq!(
        parse_date_expr("today plus 1 month plus 10 days", reference()).unwrap(),
        d(2026, 8, 18)
    );
}

#[test]
fn month_end_offset_clamps_like_calendar_arithmetic() {
    let jan_31 = d(2026, 1, 31);
    assert_eq!(
        parse_date_expr("2026-01-31 plus 1 month", jan_31).unwrap(),
        d(2026, 2, 28)
    );
}

#[test]
fn unrecognized_date_is_an_error() {
    let err = parse_date_expr("not a date", reference()).unwrap_err();
    assert_eq!(
        err,
        DateExprError::UnrecognizedDate("not a date".to_string())
    );
}

// --- Time of day ---

#[test]
fn at_connector_with_24_hour_time() {
    assert_eq!(
        parse_date_expr("yesterday at 1200", reference()).unwrap(),
        dt(2026, 7, 7, 12, 0)
    );
    assert_eq!(
        parse_date_expr("today at 14:30", reference()).unwrap(),
        dt(2026, 7, 8, 14, 30)
    );
}

#[test]
fn at_sign_connector_with_12_hour_time() {
    assert_eq!(
        parse_date_expr("td @ 1pm", reference()).unwrap(),
        dt(2026, 7, 8, 13, 0)
    );
    assert_eq!(
        parse_date_expr("td @ 1:30pm", reference()).unwrap(),
        dt(2026, 7, 8, 13, 30)
    );
    assert_eq!(
        parse_date_expr("td @ 1:30 PM", reference()).unwrap(),
        dt(2026, 7, 8, 13, 30)
    );
}

#[test]
fn twelve_am_and_pm_are_midnight_and_noon() {
    assert_eq!(
        parse_date_expr("today at 12am", reference()).unwrap(),
        dt(2026, 7, 8, 0, 0)
    );
    assert_eq!(
        parse_date_expr("today at 12pm", reference()).unwrap(),
        dt(2026, 7, 8, 12, 0)
    );
}

#[test]
fn time_offset_combines_with_at_connector() {
    // "td @ 1pm + 2 hours" -> today at 1pm, plus 2 hours -> 3pm.
    assert_eq!(
        parse_date_expr("td @ 1pm + 2 hours", reference()).unwrap(),
        dt(2026, 7, 8, 15, 0)
    );
    assert_eq!(
        parse_date_expr("td @ 1pm +2h", reference()).unwrap(),
        dt(2026, 7, 8, 15, 0)
    );
}

#[test]
fn minute_offsets() {
    assert_eq!(
        parse_date_expr("today at 1pm plus 90 minutes", reference()).unwrap(),
        dt(2026, 7, 8, 14, 30)
    );
    assert_eq!(
        parse_date_expr("today at 1pm +30min", reference()).unwrap(),
        dt(2026, 7, 8, 13, 30)
    );
}

#[test]
fn bare_time_with_no_date_implies_today() {
    assert_eq!(
        parse_date_expr("1pm", reference()).unwrap(),
        dt(2026, 7, 8, 13, 0)
    );
    assert_eq!(
        parse_date_expr("14:30", reference()).unwrap(),
        dt(2026, 7, 8, 14, 30)
    );
}

#[test]
fn keyword_followed_by_bare_time_needs_no_connector() {
    // "yd 1600" / "td 2300": no "at"/"@", no colon, no am/pm — safe
    // because the leading token is a recognized keyword, unlike a
    // two-part absolute date such as "April 2028".
    assert_eq!(
        parse_date_expr("yd 1600", reference()).unwrap(),
        dt(2026, 7, 7, 16, 0)
    );
    assert_eq!(
        parse_date_expr("td 2300", reference()).unwrap(),
        dt(2026, 7, 8, 23, 0)
    );
}

#[test]
fn year_month_absolute_date_unaffected_by_implicit_time_heuristic() {
    // "April 2028" must still mean April 1st, 2028 (year+month tier),
    // not "April" as a keyword (it isn't one) with "2028" as a time.
    assert_eq!(
        parse_date_expr("April 2028", reference()).unwrap(),
        d(2028, 4, 1)
    );
}

#[test]
fn bare_digits_without_time_marker_stays_a_year_not_a_time() {
    // "1400" alone (no ':' or am/pm, no "at"/"@") stays bare-year
    // parsing, not a time — avoids colliding with the pre-existing
    // bare-year behavior.
    assert_eq!(parse_date_expr("1400", reference()).unwrap(), d(1400, 1, 1));
}

#[test]
fn bare_digits_after_an_offset_are_a_time_not_a_year() {
    // "+2d 0600": once an offset is already present elsewhere in the
    // expression, a lone leftover bare 3-4 digit token is far more
    // plausibly a clock time than a bare year (nobody offsets a bare
    // year by days), so it's read as 06:00 with the date defaulting
    // to today, then the +2 day offset applied.
    assert_eq!(
        parse_date_expr("+2d 0600", reference()).unwrap(),
        dt(2026, 7, 10, 6, 0)
    );
    assert_eq!(
        parse_date_expr("0600 +2d", reference()).unwrap(),
        dt(2026, 7, 10, 6, 0)
    );
}

#[test]
fn bare_year_with_offset_still_a_year_when_not_a_valid_time() {
    // "9999" has the ambiguous 4-digit shape, but doesn't parse as a
    // valid 24-hour time (hour 99, minute 99 are both out of range),
    // so the had_offsets relaxation correctly leaves it as a bare
    // year rather than forcing a time interpretation onto it.
    assert_eq!(
        parse_date_expr("9999 plus 1 month", reference()).unwrap(),
        d(9999, 2, 1)
    );
}

#[test]
fn unrecognized_time_is_an_error() {
    let err = parse_date_expr("today at 25:99", reference()).unwrap_err();
    assert_eq!(err, DateExprError::UnrecognizedTime("25:99".to_string()));
}

// --- ISO-8601-style "T" date/time separator ---

#[test]
fn iso_t_separator_glues_slash_date_to_bare_4_digit_time() {
    // The other exact reported example: "12/10T1234".
    assert_eq!(
        parse_date_expr("12/10T1234", reference()).unwrap(),
        dt(2026, 12, 10, 12, 34)
    );
}

#[test]
fn iso_t_separator_glues_full_iso_date_to_time_with_seconds() {
    assert_eq!(
        parse_date_expr("2025-12-01T12:23:23", reference()).unwrap(),
        NaiveDate::from_ymd_opt(2025, 12, 1)
            .unwrap()
            .and_hms_opt(12, 23, 23)
            .unwrap()
    );
}

#[test]
fn iso_t_separator_is_case_insensitive() {
    assert_eq!(
        parse_date_expr("2025-12-01t12:23:23", reference()).unwrap(),
        parse_date_expr("2025-12-01T12:23:23", reference()).unwrap()
    );
}

#[test]
fn iso_t_separator_works_with_dash_date_and_colon_time_no_seconds() {
    assert_eq!(
        parse_date_expr("12-10T12:34", reference()).unwrap(),
        dt(2026, 12, 10, 12, 34)
    );
}

#[test]
fn iso_t_separator_works_with_12_hour_and_military_time() {
    assert_eq!(
        parse_date_expr("12/10T2pm", reference()).unwrap(),
        dt(2026, 12, 10, 14, 0)
    );
    assert_eq!(
        parse_date_expr("12/17T2023hrs", reference()).unwrap(),
        dt(2026, 12, 17, 20, 23)
    );
}

#[test]
fn iso_t_separator_works_with_full_year_explicit_date() {
    assert_eq!(
        parse_date_expr("07/08/2020T0900", reference()).unwrap(),
        dt(2020, 7, 8, 9, 0)
    );
}

#[test]
fn iso_t_separator_works_with_year_month_and_bare_year_dates() {
    // Day (and month, for the bare-year case) default the same way
    // they would without a "T" time attached.
    assert_eq!(
        parse_date_expr("2028-04T1200", reference()).unwrap(),
        dt(2028, 4, 1, 12, 0)
    );
    assert_eq!(
        parse_date_expr("2028T1200", reference()).unwrap(),
        dt(2028, 1, 1, 12, 0)
    );
}

#[test]
fn iso_t_separator_combines_with_a_trailing_offset() {
    assert_eq!(
        parse_date_expr("2025-12-01T12:00 +2 days", reference()).unwrap(),
        NaiveDate::from_ymd_opt(2025, 12, 3)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap()
    );
    assert_eq!(
        parse_date_expr("2025-12-01T12:00 +2d", reference()).unwrap(),
        NaiveDate::from_ymd_opt(2025, 12, 3)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap()
    );
}

#[test]
fn iso_t_separator_invalid_time_is_still_an_error() {
    let err = parse_date_expr("12/10T99", reference()).unwrap_err();
    assert_eq!(err, DateExprError::UnrecognizedTime("99".to_string()));
}

#[test]
fn t_containing_words_without_iso_shape_are_unaffected() {
    // Regression guard: weekday abbreviations and the "at" connector
    // itself both contain a 't' but must keep behaving exactly as
    // before — no accidental splitting.
    assert_eq!(parse_date_expr("sat", reference()).unwrap(), d(2026, 7, 11));
    assert_eq!(
        parse_date_expr("today at 1200", reference()).unwrap(),
        dt(2026, 7, 8, 12, 0)
    );
}
