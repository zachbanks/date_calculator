//! Black-box tests that invoke the compiled `date_calculator` binary and
//! check its stdout/stderr/exit code, as a real user would experience it.
//!
//! These complement the unit tests in `src/`, which test the parsing and
//! arithmetic logic directly; these tests instead verify argument
//! handling, output formatting, and error reporting through the actual
//! CLI surface.

use assert_cmd::Command;
use predicates::prelude::PredicateBooleanExt;
use predicates::str::contains;
use std::io::Write;

/// Builds a `Command` for the compiled binary with the config-file lookup
/// env vars cleared, so these tests aren't affected by whatever config
/// file (if any) happens to exist on the machine running them.
fn cmd() -> Command {
    let mut c = Command::cargo_bin("date_calculator").expect("binary should build");
    c.env_remove("DATE_CALCULATOR_CONFIG")
        .env_remove("XDG_CONFIG_HOME")
        .env("TZ", "America/New_York");
    c
}

#[test]
fn single_argument_defaults_start_to_today() {
    cmd()
        .args(["--reference", "2026-07-08", "2026-07-22"])
        .assert()
        .success()
        .stdout(contains("14 days"))
        .stdout(contains("14 total days"));
}

#[test]
fn single_argument_accepts_leading_hyphen_offset() {
    cmd()
        .args(["--reference", "2026-07-08", "-21y"])
        .assert()
        .success()
        .stdout(contains("21 years"));
}

#[test]
fn zero_arguments_is_a_clean_usage_error() {
    cmd()
        .assert()
        .failure()
        .stderr(contains("required arguments were not provided"));
}

#[test]
fn three_unquoted_tokens_split_one_and_two() {
    // Odd token count: START gets 1 token, END gets the remaining 2.
    cmd()
        .args(["--reference", "2026-07-08", "yd", "td", "2300"])
        .assert()
        .success()
        .stdout(contains("Start: Tuesday, July 07, 2026 00:00"))
        .stdout(contains("End:   Wednesday, July 08, 2026 23:00"));
}

#[test]
fn four_unquoted_tokens_split_evenly_date_time_date_time() {
    // The exact example from the feature request: no quotes, no "at"/"@".
    cmd()
        .args(["--reference", "2026-07-08", "yd", "1600", "td", "2300"])
        .assert()
        .success()
        .stdout(contains("1 day, 7 hours"))
        .stdout(contains("Start: Tuesday, July 07, 2026 16:00"))
        .stdout(contains("End:   Wednesday, July 08, 2026 23:00"))
        .stdout(contains("31:00:00"));
}

#[test]
fn exact_hms_total_line_only_appears_for_time_aware_results() {
    cmd()
        .args(["--reference", "2026-07-08", "2026-01-01", "2026-02-01"])
        .assert()
        .success()
        .stdout(contains("total days"))
        .stdout(contains(":00:00").not());
}

#[test]
fn reports_days_between_absolute_dates() {
    cmd()
        .args(["2026-01-01", "2026-01-08"])
        .assert()
        .success()
        .stdout(contains("7 days"))
        .stdout(contains("7 total days"));
}

#[test]
fn defaults_missing_year_to_reference_year() {
    cmd()
        .args(["--reference", "2026-07-08", "March 5", "July 8"])
        .assert()
        .success()
        .stdout(contains("4 months, 3 days"));
}

#[test]
fn understands_relative_keywords_and_worded_offsets() {
    cmd()
        .args(["--reference", "2026-07-08", "today", "today plus two weeks"])
        .assert()
        .success()
        .stdout(contains("14 days"))
        .stdout(contains("14 total days"));
}

#[test]
fn offset_target_merges_the_projected_date_into_the_result_line() {
    cmd()
        .args(["--reference", "2026-07-08", "yd", "+10w"])
        .assert()
        .success()
        .stdout(contains(
            "Wed, Sept 16, 2026 :: 2 months, 9 days (71 total days)",
        ))
        .stdout(contains("Projected:").not());
}

#[test]
fn compact_shorthand_starting_with_a_hyphen_is_not_mistaken_for_a_flag() {
    // Regression test: clap treats leading "-" as a flag by default,
    // which broke "td -21y" with "unexpected argument" before start/end
    // were marked allow_hyphen_values in cli.rs.
    cmd()
        .args(["--reference", "2026-07-08", "td", "td -21y"])
        .assert()
        .success()
        .stdout(contains("21 years"));
}

#[test]
fn exact_reported_bug_dcalc_td_dash_21y() {
    // The literal command from the bug report: bare "dcalc td -21y" as
    // two positional args, no --reference override.
    cmd()
        .args(["td", "-21y"])
        .assert()
        .success()
        .stdout(contains("21 years"));
}

#[test]
fn understands_abbreviated_unit_words() {
    cmd()
        .args(["--reference", "2026-07-08", "today", "today -21 yrs"])
        .assert()
        .success()
        .stdout(contains("21 years"));
}

#[test]
fn understands_ago_suffix() {
    cmd()
        .args(["--reference", "2026-07-08", "2 weeks ago", "today"])
        .assert()
        .success()
        .stdout(contains("14 days"))
        .stdout(contains("14 total days"));
}

#[test]
fn short_format_flag() {
    cmd()
        .args([
            "--reference",
            "2026-07-08",
            "--format",
            "short",
            "2024-06-15",
            "today",
        ])
        .assert()
        .success()
        .stdout(contains("753 days"))
        // Short format should not include the calendar breakdown.
        .stdout(contains("months").not());
}

#[test]
fn order_of_arguments_does_not_change_the_magnitude() {
    // The magnitude is symmetric regardless of argument order (Start/End
    // themselves correctly differ, since they echo the literal input
    // order — only the day-count line is order-independent).
    let forward = cmd()
        .args(["--reference", "2026-07-08", "today", "yesterday"])
        .output()
        .unwrap();
    let backward = cmd()
        .args(["--reference", "2026-07-08", "yesterday", "today"])
        .output()
        .unwrap();
    let forward_out = String::from_utf8_lossy(&forward.stdout);
    let backward_out = String::from_utf8_lossy(&backward.stdout);
    assert!(forward_out.contains("1 day") && forward_out.contains("1 total day"));
    assert!(backward_out.contains("1 day") && backward_out.contains("1 total day"));
    assert!(!forward_out.contains("note"));
}

#[test]
fn rejects_unparseable_date_with_nonzero_exit() {
    cmd()
        .args(["--reference", "2026-07-08", "not a real date", "today"])
        .assert()
        .failure()
        .stderr(contains("could not parse"));
}

#[test]
fn rejects_malformed_reference_flag() {
    cmd()
        .args(["--reference", "not-a-date", "today", "today"])
        .assert()
        .failure()
        .stderr(contains("invalid --reference date"));
}

#[test]
fn help_flag_documents_usage() {
    cmd()
        .arg("--help")
        .assert()
        .success()
        .stdout(contains("START defaults to today"));
}

#[test]
fn help_flag_includes_examples_section() {
    cmd()
        .arg("--help")
        .assert()
        .success()
        .stdout(contains("EXAMPLES:"))
        .stdout(contains("date_calculator now wed"))
        .stdout(contains("date_calculator yd 1600 td 2300"));
}

#[test]
fn builtin_short_aliases_work_end_to_end() {
    cmd()
        .args(["--reference", "2026-07-08", "td", "tm"])
        .assert()
        .success()
        .stdout(contains("1 day"))
        .stdout(contains("1 total day"));
}

#[test]
fn custom_config_alias_is_honored() {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    writeln!(file, "[aliases]\n2moro = \"tomorrow\"").unwrap();

    cmd()
        .args([
            "--config",
            file.path().to_str().unwrap(),
            "--reference",
            "2026-07-08",
            "today",
            "2moro",
        ])
        .assert()
        .success()
        .stdout(contains("1 day"))
        .stdout(contains("1 total day"));
}

#[test]
fn missing_explicit_config_path_is_an_error() {
    cmd()
        .args([
            "--config",
            "/nonexistent/does-not-exist.toml",
            "today",
            "today",
        ])
        .assert()
        .failure()
        .stderr(contains("invalid config"));
}

#[test]
fn malformed_config_is_an_error() {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    writeln!(file, "[aliases]\noops = \"nextweek\"").unwrap();

    cmd()
        .args(["--config", file.path().to_str().unwrap(), "today", "today"])
        .assert()
        .failure()
        .stderr(contains("invalid config"));
}

#[test]
fn at_connector_with_24_hour_time() {
    cmd()
        .args([
            "--reference",
            "2026-07-08",
            "yesterday at 1200",
            "today at 1300",
        ])
        .assert()
        .success()
        .stdout(contains("1 day, 1 hour"))
        .stdout(contains("25:00:00"));
}

#[test]
fn at_sign_with_12_hour_time_and_offset() {
    // The exact example from the feature request: "td @ 1pm" is the
    // anchor for both sides, so the "+2 hours" offset on END alone
    // should show up as a clean "2 hours" diff.
    cmd()
        .args([
            "--reference",
            "2026-07-08",
            "td @ 1pm",
            "td @ 1pm + 2 hours",
        ])
        .assert()
        .success()
        .stdout(contains("2 hours"));
}

#[test]
fn bare_time_alone_implies_today() {
    cmd()
        .args(["--reference", "2026-07-08", "12pm", "1pm"])
        .assert()
        .success()
        .stdout(contains("1 hour"));
}

#[test]
fn now_carries_the_reference_time_regression() {
    // Regression: "dcalc now +2d 0600" previously misparsed the bare
    // "0600" as year 600 (start ended up ~1400 years off) instead of a
    // clock time. With --reference (date-only), "now" resolves to
    // midnight just like "today", so this is start=2026-07-08 00:00,
    // end=2026-07-10 06:00.
    cmd()
        .args(["--reference", "2026-07-08", "now", "+2d", "0600"])
        .assert()
        .success()
        .stdout(contains("2 days, 6 hours"))
        .stdout(contains("Start: Wednesday, July 08, 2026 00:00"))
        .stdout(contains("End:   Friday, July 10, 2026 06:00"));
}

#[test]
fn dcalc_now_wed_the_exact_feature_request() {
    // reference 2026-07-08 is a Wednesday; bare "wed" means next
    // Wednesday (7 days out, not today), matching the feature request:
    // "dcalc now wed" -> time from now to next Wednesday. Both sides
    // resolve to midnight here (--reference is date-only), so no
    // Start/End echo is expected — just the plain day count.
    cmd()
        .args(["--reference", "2026-07-08", "now", "wed"])
        .assert()
        .success()
        .stdout(contains("7 days"))
        .stdout(contains("7 total days"));
}

#[test]
fn today_last_tue_1500_the_exact_reported_bug() {
    // Regression: "dcalc today last tue 1500" previously blind-split 4
    // tokens as 2-and-2 ("today last" / "tue 1500"), neither of which
    // parses, giving 'error: invalid start date "today last"'. reference
    // 2026-07-08 is a Wednesday, so "last tue" is 2026-07-07.
    cmd()
        .args(["--reference", "2026-07-08", "today", "last", "tue", "1500"])
        .assert()
        .success()
        .stdout(contains("9 hours"))
        .stdout(contains("Start: Wednesday, July 08, 2026 00:00"))
        .stdout(contains("End:   Tuesday, July 07, 2026 15:00"));
}

#[test]
fn slash_date_with_space_separated_year() {
    // Regression: "12/17 2023" (space before the year, instead of a
    // third slash) previously failed to parse at all — only the
    // all-slash "12/17/2023" form worked.
    cmd()
        .args(["--reference", "2026-07-08", "12/17 2023"])
        .assert()
        .success()
        .stdout(contains("End:   Sunday, December 17, 2023"));
}

#[test]
fn dcalc_td_1200_12_17_2023hrs_the_exact_reported_bug() {
    // The literal reported command: "2023hrs" was silently absorbed as
    // a +2023 hour offset (2026-12-17 + 2023h = 2027-03-11), instead of
    // military time 20:23 attached to 12/17 of the reference year.
    cmd()
        .args([
            "--reference",
            "2026-07-08",
            "td",
            "1200",
            "12/17",
            "2023hrs",
        ])
        .assert()
        .success()
        .stdout(contains("Start: Wednesday, July 08, 2026 12:00"))
        .stdout(contains("End:   Thursday, December 17, 2026 20:23"));
}

#[test]
fn weekday_abbreviations_end_to_end() {
    cmd()
        .args(["--reference", "2026-07-08", "now", "f"])
        .assert()
        .success()
        .stdout(contains("2 days"))
        .stdout(contains("2 total days"));

    cmd()
        .args(["--reference", "2026-07-08", "now", "monday"])
        .assert()
        .success()
        .stdout(contains("5 days"))
        .stdout(contains("5 total days"));
}

#[test]
fn prev_weekday_end_to_end() {
    cmd()
        .args(["--reference", "2026-07-08", "now", "last wed"])
        .assert()
        .success()
        .stdout(contains("7 days"))
        .stdout(contains("7 total days"));
}

#[test]
fn weekday_with_time_end_to_end() {
    cmd()
        .args(["--reference", "2026-07-08", "now", "wed 1500"])
        .assert()
        .success()
        .stdout(contains("End:   Wednesday, July 15, 2026 15:00"));
}

#[test]
fn time_aware_result_echoes_start_and_end_in_24_hour_by_default() {
    cmd()
        .args(["--reference", "2026-07-08", "td @ 1pm", "td @ 3pm"])
        .assert()
        .success()
        .stdout(contains("Start: Wednesday, July 08, 2026 13:00"))
        .stdout(contains("End:   Wednesday, July 08, 2026 15:00"));
}

#[test]
fn time_format_flag_switches_to_12_hour_echo() {
    cmd()
        .args([
            "--reference",
            "2026-07-08",
            "--time-format",
            "hour12",
            "td @ 1pm",
            "td @ 3pm",
        ])
        .assert()
        .success()
        .stdout(contains("Start: Wednesday, July 08, 2026 1:00 PM"))
        .stdout(contains("End:   Wednesday, July 08, 2026 3:00 PM"));
}

#[test]
fn pure_date_result_echoes_start_end_as_long_dates_with_no_time() {
    cmd()
        .args(["--reference", "2026-07-08", "2026-01-01", "2026-02-01"])
        .assert()
        .success()
        .stdout(contains("Start: Thursday, January 01, 2026"))
        .stdout(contains("End:   Sunday, February 01, 2026"))
        // No clock time appended when the expression carried none.
        .stdout(contains("2026 0").not());
}

#[test]
fn iso_t_separator_the_two_exact_reported_examples() {
    // "12/10T1234" and "2025-12-01T12:23:23": the literal reported
    // examples for gluing a time onto a date with "T" instead of "at"/"@".
    cmd()
        .args(["--reference", "2026-07-08", "today", "12/10T1234"])
        .assert()
        .success()
        .stdout(contains("End:   Thursday, December 10, 2026 12:34"));

    cmd()
        .args(["--reference", "2026-07-08", "today", "2025-12-01T12:23:23"])
        .assert()
        .success()
        .stdout(contains("End:   Monday, December 01, 2025 12:23"));
}

#[test]
fn iso_t_separator_uppercase_t_works_same_as_lowercase() {
    cmd()
        .args(["--reference", "2026-07-08", "today", "12/10t1234"])
        .assert()
        .success()
        .stdout(contains("End:   Thursday, December 10, 2026 12:34"));
}

#[test]
fn unrecognized_time_of_day_is_an_error() {
    cmd()
        .args(["--reference", "2026-07-08", "today at 25:99", "today"])
        .assert()
        .failure()
        .stderr(contains("could not parse \"25:99\" as a time of day"));
}

#[test]
fn offset_glued_to_a_date_with_no_spaces() {
    // Date first or offset first, both resolve to the same target.
    for expr in ["11/24/2026+90d", "90d+11/24/2026"] {
        cmd()
            .args(["--reference", "2026-12-05", expr])
            .assert()
            .success()
            .stdout(contains("End:   Monday, February 22, 2027"));
    }
    cmd()
        .args(["--reference", "2026-12-05", "11/24/2026-90d"])
        .assert()
        .success()
        .stdout(contains("End:   Wednesday, August 26, 2026"));
}

#[test]
fn in_zone_converts_a_zoned_time() {
    cmd()
        .args(["--reference", "2026-07-08", "9pm PST in UTC"])
        .assert()
        .success()
        .stdout(contains("From: Wednesday, July 08, 2026 21:00 PDT"))
        .stdout(contains("To:   Thursday, July 09, 2026 04:00 UTC"));
}

#[test]
fn in_zone_converts_now_from_the_home_zone_unquoted() {
    // --reference anchors "now" at midnight in the home zone (TZ).
    cmd()
        .args(["--reference", "2026-07-08", "now", "in", "Asia/Tokyo"])
        .assert()
        .success()
        .stdout(contains("From: Wednesday, July 08, 2026 00:00 EDT"))
        .stdout(contains("To:   Wednesday, July 08, 2026 13:00 JST"));
}

#[test]
fn zoned_end_is_measured_in_the_home_zone_and_shows_the_original() {
    cmd()
        .args(["--reference", "2026-07-08", "td @ 1800", "9pm PST"])
        .assert()
        .success()
        .stdout(contains("End:   Thursday, July 09, 2026 00:00 (21:00 PDT)"))
        .stdout(contains("6 hours"));
}

#[test]
fn two_dates_with_in_zone_are_shown_in_that_zone() {
    cmd()
        .args(["--reference", "2026-07-08", "td @ 1800", "9pm PST in UTC"])
        .assert()
        .success()
        .stdout(contains("Start: Wednesday, July 08, 2026 22:00 UTC"))
        .stdout(contains("End:   Thursday, July 09, 2026 04:00 UTC"))
        .stdout(contains("6 hours"));
}

#[test]
fn unknown_zone_is_an_error() {
    cmd()
        .args(["--reference", "2026-07-08", "9pm XST"])
        .assert()
        .failure()
        .stderr(contains("unknown time zone \"XST\""));
}

#[test]
fn zone_without_time_is_an_error() {
    cmd()
        .args(["--reference", "2026-07-08", "12/25 PST"])
        .assert()
        .failure()
        .stderr(contains("needs a time of day"));
}

#[test]
fn config_zone_override_is_honored() {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    writeln!(file, "[zones]\nCST = \"Asia/Shanghai\"").unwrap();
    cmd()
        .args([
            "--config",
            file.path().to_str().unwrap(),
            "--reference",
            "2026-07-08",
            "9am CST in UTC",
        ])
        .assert()
        .success()
        .stdout(contains("To:   Wednesday, July 08, 2026 01:00 UTC"));
}
