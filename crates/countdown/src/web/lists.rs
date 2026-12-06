//! The list pages: Countdowns (with quick add and undo) and Trash.

use super::cards::{cards, preview as preview_line, quick_add as quick_add_form};
use super::layout::{error_line, page};
use super::{AppState, WebResult, rerender};
use crate::app::{App, AppResult, EntryInput};
use crate::model::EntryState;
use crate::view::EntryView;
use axum::extract::{Form, Query, State};
use axum::response::{IntoResponse, Redirect, Response};
use maud::{Markup, html};
use serde::Deserialize;

/// How often an open Countdowns page reloads its cards, so countdowns
/// and alert chips stay current.
const REFRESH: &str = "every 60s";

#[derive(Deserialize)]
pub struct ListQuery {
    /// An entry just trashed or archived: offer to undo it.
    undone: Option<i64>,
}

#[derive(Deserialize)]
pub struct LineForm {
    #[serde(default)]
    line: String,
}

/// Active and Done cards, soonest first.
struct Lists {
    active: Vec<EntryView>,
    done: Vec<EntryView>,
}

impl Lists {
    fn load(app: &App) -> AppResult<Lists> {
        Ok(Lists {
            active: app.entries(EntryState::Active)?,
            done: app.entries(EntryState::Done)?,
        })
    }

    fn markup(&self) -> Markup {
        html! {
            @if self.active.is_empty() {
                p.help { "Nothing counting down yet. Add a date above." }
            }
            (cards(&self.active))
            @if !self.done.is_empty() {
                h2 { "Done" }
                (cards(&self.done))
            }
        }
    }
}

pub async fn countdowns(State(app): State<AppState>, Query(q): Query<ListQuery>) -> WebResult {
    let undo = q.undone.map(|id| app.entry(id)).transpose()?;
    Ok(countdowns_page(
        &Lists::load(&app)?,
        undo.as_ref(),
        "",
        None,
    ))
}

/// Just the cards, for the periodic htmx refresh.
pub async fn card_lists(State(app): State<AppState>) -> WebResult {
    Ok(Lists::load(&app)?.markup())
}

fn countdowns_page(
    lists: &Lists,
    undo: Option<&EntryView>,
    line: &str,
    error: Option<&str>,
) -> Markup {
    page(
        "Countdowns",
        "/",
        html! {
            @if let Some(entry) = undo { (undo_bar(entry)) }
            (quick_add_form(line, error))
            div hx-get="/cards" hx-trigger=(REFRESH) { (lists.markup()) }
        },
    )
}

/// "“Dentist” moved to Trash. [Undo]" after a delete or archive.
fn undo_bar(entry: &EntryView) -> Markup {
    let moved = match entry.state {
        EntryState::Trashed => "moved to Trash",
        EntryState::Archived => "archived",
        _ => return html! {},
    };
    html! {
        div.row.undo role="status" {
            span { "“" (entry.title) "” " (moved) "." }
            form method="post" action={ "/entries/" (entry.id) "/restore" } {
                button.plain type="submit" { "Undo" }
            }
        }
    }
}

/// Quick add: back to the list, or the list again with the error and
/// the line as typed.
pub async fn quick_add(State(app): State<AppState>, Form(form): Form<LineForm>) -> Response {
    let input = EntryInput {
        line: Some(form.line.clone()),
        ..EntryInput::default()
    };
    match app.create_entry(input) {
        Ok(_) => Redirect::to("/").into_response(),
        Err(err) => rerender(err, |message| {
            Ok(countdowns_page(
                &Lists::load(&app)?,
                None,
                &form.line,
                Some(message),
            ))
        }),
    }
}

/// The live preview under the quick-add field (an htmx fragment).
pub async fn preview(State(app): State<AppState>, Query(form): Query<LineForm>) -> Markup {
    if form.line.trim().is_empty() {
        return html! {};
    }
    match app.preview_line(&form.line) {
        Ok(parsed) => preview_line(&parsed),
        Err(err) => error_line(Some(&err.message)),
    }
}

/// Trash (kept 30 days) and the archive.
pub async fn trash(State(app): State<AppState>) -> WebResult {
    let trashed = app.entries(EntryState::Trashed)?;
    let archived = app.entries(EntryState::Archived)?;
    Ok(page(
        "Trash",
        "/trash",
        html! {
            h1 { "Trash" }
            p.help { "Deleted entries are kept for 30 days. Open one to restore it." }
            @if trashed.is_empty() { p.help { "Trash is empty." } }
            (cards(&trashed))
            @if !archived.is_empty() {
                h2 { "Archived" }
                (cards(&archived))
            }
        },
    ))
}
