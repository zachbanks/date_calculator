//! The Calculator tab: dcalc in the browser. Same core, same lines.
//! Plain labels and date pickers up front; the syntax lives in a
//! reference sheet that can be shown and hidden.

use super::AppState;
use super::layout::{error_line, page};
use crate::app::{ParseInput, ParseResult};
use axum::extract::{Query, State};
use maud::{Markup, html};
use serde::Deserialize;

/// The calculator fields, as typed.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct CalcForm {
    start: String,
    end: String,
    #[serde(rename = "in")]
    in_zone: String,
}

/// The reference sheet: (what, examples).
const REFERENCE: [(&str, &[(&str, &str)]); 5] = [
    (
        "Dates",
        &[
            ("12/25 · 12/25/2026 · 12-25-26", "Month first"),
            ("2026-12-25 · 2026/12/25", "Year first"),
            ("Dec 25 · December 25, 2026 · 25 Dec 2026", "Written out"),
            ("12.25.2026", "Dotted"),
        ],
    ),
    (
        "Relative",
        &[
            ("today · td · tm · yd", "Today, tomorrow, yesterday"),
            ("next fri · last tue · fri", "Weekdays"),
            ("+10w · -3d · +2mo · +1y", "From today (d, w, mo, y)"),
            ("12/25 +2w", "From a date"),
        ],
    ),
    (
        "Times",
        &[
            ("9pm · 9:30am · 21:30 · 2130hrs", "Clock times"),
            ("tm 6pm · 12/25 at 9am", "After a date"),
            ("+3h · +90m", "Hours and minutes (m is minutes)"),
        ],
    ),
    (
        "Time Zones",
        &[
            ("9pm PST · 12/25 9am UTC", "Abbreviations"),
            ("9pm Asia/Tokyo", "Full zone names"),
            ("Time Zone field: UTC", "Shows the result in that zone"),
        ],
    ),
    (
        "Tips",
        &[
            ("Blank Start", "Counts from now"),
            ("Calendar button", "Picks a date; a typed time is kept"),
            ("Bookmark the page", "The URL keeps the calculation"),
        ],
    ),
];

/// The tab. With an end date in the query it shows the result too, so
/// a calculation can be bookmarked.
pub async fn calculator(State(app): State<AppState>, Query(form): Query<CalcForm>) -> Markup {
    page(
        "Calculator",
        "/calculator",
        html! {
            div.list-head {
                h1 { "Calculator" }
                button.plain.small type="button" data-toggle="calc-ref" aria-controls="calc-ref" {
                    "Syntax Reference" kbd { "R" }
                }
            }
            div.calc-grid {
                section.panel {
                    form.stack method="get" action="/calculator"
                        hx-get="/calculator/result" hx-target="#result"
                        hx-trigger="input changed delay:300ms, submit" {
                        (date_field("Start", "start", &form.start, "Now"))
                        (date_field("End", "end", &form.end, "Dec 25, 2026 9pm"))
                        label {
                            "Show In Time Zone"
                            input type="text" name="in" value=(form.in_zone)
                                placeholder="Home Zone" autocomplete="off" spellcheck="false";
                        }
                        button type="submit" { "Calculate" }
                    }
                    div #result .result aria-live="polite" { (lines(&app, &form)) }
                }
                (reference())
            }
        },
    )
}

/// A typed date field with a calendar button beside it. app.js copies a
/// picked date into the text field and keeps any typed time.
fn date_field(label: &str, name: &str, value: &str, placeholder: &str) -> Markup {
    html! {
        label {
            (label)
            span.date-field {
                input type="text" name=(name) value=(value) placeholder=(placeholder)
                    autocomplete="off" spellcheck="false";
                span.picker title="Pick a Date" {
                    "📅"
                    input type="date" tabindex="-1" aria-label={ "Pick " (label) " Date" }
                        data-picker-for=(name);
                }
            }
        }
    }
}

/// The syntax sheet, hidden until asked for; app.js remembers the choice.
fn reference() -> Markup {
    html! {
        aside.panel.reference #calc-ref hidden {
            h2 { "Syntax Reference" }
            @for (group, rows) in REFERENCE {
                h3.section-label { (group) }
                dl {
                    @for (example, meaning) in rows { dt { code { (example) } } dd { (meaning) } }
                }
            }
        }
    }
}

/// Just the result, for htmx.
pub async fn result(State(app): State<AppState>, Query(form): Query<CalcForm>) -> Markup {
    lines(&app, &form)
}

/// The calculation's lines, an error, or nothing while the end is blank.
fn lines(app: &AppState, form: &CalcForm) -> Markup {
    if form.end.trim().is_empty() {
        return html! { p.help { "Type or pick an end date." } };
    }
    let input = ParseInput {
        start: Some(form.start.clone()),
        end: Some(form.end.clone()),
        in_zone: Some(form.in_zone.clone()),
        ..ParseInput::default()
    };
    match app.parse(input) {
        Ok(ParseResult::Calc { lines }) => html! { pre.calc { (lines.join("\n")) } },
        Ok(ParseResult::Entry(_)) => html! {},
        Err(err) => error_line(Some(&err.message)),
    }
}
