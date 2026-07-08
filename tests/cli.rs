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

fn cmd() -> Command {
    Command::cargo_bin("date_calculator").expect("binary should build")
}

#[test]
fn reports_days_between_absolute_dates() {
    cmd()
        .args(["2026-01-01", "2026-01-08"])
        .assert()
        .success()
        .stdout(contains("7 days (7 total days)"));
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
        .stdout(contains("14 days (14 total days)"));
}

#[test]
fn understands_ago_suffix() {
    cmd()
        .args(["--reference", "2026-07-08", "2 weeks ago", "today"])
        .assert()
        .success()
        .stdout(contains("14 days (14 total days)"));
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
fn notes_when_end_precedes_start() {
    cmd()
        .args(["--reference", "2026-07-08", "today", "yesterday"])
        .assert()
        .success()
        .stdout(contains("end date is before start date"));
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
        .stdout(contains("Start date expression"));
}
