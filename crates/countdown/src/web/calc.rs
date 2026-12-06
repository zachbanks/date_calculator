//! The Calculator tab: dcalc in the browser. Same core, same lines.

use super::AppState;
use super::layout::{error_line, page};
use crate::app::{ParseInput, ParseResult};
use axum::extract::{Query, State};
use maud::{Markup, html};
use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize)]
pub struct CalcForm {
    #[serde(default)]
    start: String,
    #[serde(default)]
    end: String,
    #[serde(default, rename = "in")]
    in_zone: String,
}

/// The tab. With an end date in the query it shows the result too, so
/// a calculation can be bookmarked.
pub async fn calculator(State(app): State<AppState>, Query(f): Query<CalcForm>) -> Markup {
    let result = if f.end.trim().is_empty() {
        html! {}
    } else {
        lines(&app, &f)
    };
    page(
        "Calculator",
        "/calculator",
        html! {
            h1 { "Calculator" }
            form.stack method="get" action="/calculator"
                hx-get="/calculator/result" hx-target="#result"
                hx-trigger="input changed delay:300ms, submit" {
                label { "Start (blank is today)" input type="text" name="start" value=(f.start) placeholder="yd"; }
                label { "End" input type="text" name="end" value=(f.end) placeholder="+10w, 12/25, 9pm PST" autofocus; }
                label { "In zone (optional)" input type="text" name="in" value=(f.in_zone) placeholder="UTC, Asia/Tokyo"; }
                button type="submit" { "Calculate" }
            }
            div #result aria-live="polite" { (result) }
            p.help { "Same syntax as dcalc: today/td, yd, tm, +10w, -3d, 12/25, 9pm PST, … in UTC." }
        },
    )
}

/// Just the result, for htmx.
pub async fn result(State(app): State<AppState>, Query(f): Query<CalcForm>) -> Markup {
    if f.end.trim().is_empty() {
        return html! {};
    }
    lines(&app, &f)
}

fn lines(app: &AppState, f: &CalcForm) -> Markup {
    let input = ParseInput {
        start: Some(f.start.clone()),
        end: Some(f.end.clone()),
        in_zone: Some(f.in_zone.clone()),
        ..ParseInput::default()
    };
    match app.parse(input) {
        Ok(ParseResult::Calc { lines }) => html! { pre.calc { (lines.join("\n")) } },
        Ok(ParseResult::Entry(_)) => html! {},
        Err(e) => error_line(Some(&e.message)),
    }
}
