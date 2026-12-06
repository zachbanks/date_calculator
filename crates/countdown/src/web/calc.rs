//! The Calculator tab: dcalc in the browser. Same core, same lines.

use super::AppState;
use super::layout::{error_line, page, text_field};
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

/// The tab. With an end date in the query it shows the result too, so
/// a calculation can be bookmarked.
pub async fn calculator(State(app): State<AppState>, Query(form): Query<CalcForm>) -> Markup {
    page(
        "Calculator",
        "/calculator",
        html! {
            h1 { "Calculator" }
            form.stack method="get" action="/calculator"
                hx-get="/calculator/result" hx-target="#result"
                hx-trigger="input changed delay:300ms, submit" {
                (text_field("Start (blank is today)", "start", &form.start, "yd"))
                (text_field("End", "end", &form.end, "+10w, 12/25, 9pm PST"))
                (text_field("In zone (optional)", "in", &form.in_zone, "UTC, Asia/Tokyo"))
                button type="submit" { "Calculate" }
            }
            div #result aria-live="polite" { (lines(&app, &form)) }
            p.help { "Same syntax as dcalc: today/td, yd, tm, +10w, -3d, 12/25, 9pm PST, … in UTC." }
        },
    )
}

/// Just the result, for htmx.
pub async fn result(State(app): State<AppState>, Query(form): Query<CalcForm>) -> Markup {
    lines(&app, &form)
}

/// The calculation's lines, an error, or nothing while the end is blank.
fn lines(app: &AppState, form: &CalcForm) -> Markup {
    if form.end.trim().is_empty() {
        return html! {};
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
