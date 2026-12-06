//! Groups in the web UI: the picker on the edit form, and the Groups
//! panel on Settings to rename or delete one.

use super::layout::{error_line, page};
use super::{AppState, WebError, rerender};
use axum::extract::{Form, State};
use axum::response::{IntoResponse, Redirect, Response};
use maud::{Markup, html};
use serde::Deserialize;

/// Where a group change lands: the Groups panel on Settings.
const BACK: &str = "/settings#groups";

/// The group picker: None, each group as a chip, and a field for a new
/// group. `value` is the entry's group ("" for none); `new` is a typed
/// new name to show again after an error.
pub fn group_picker(value: &str, new: &str, names: &[String]) -> Markup {
    let mut names = names.to_vec();
    if !value.is_empty() && !names.iter().any(|n| n == value) {
        names.push(value.to_string());
    }
    html! {
        fieldset.group-picker {
            legend { "Group" a.manage href=(BACK) { "Manage" } }
            div.chips {
                label.chip-choice {
                    input type="radio" name="group" value="" checked[value.is_empty()];
                    span { "None" }
                }
                @for name in &names {
                    label.chip-choice {
                        input type="radio" name="group" value=(name) checked[value == name];
                        span { (name) }
                    }
                }
                input.new-chip type="text" name="new_group" value=(new) placeholder="+ New Group"
                    maxlength="40" autocomplete="off" aria-label="New Group";
            }
        }
    }
}

/// The Groups panel on Settings: each group with its count, a name
/// field that renames on change, and Delete.
pub fn section(counts: &[(String, usize)], error: Option<&str>) -> Markup {
    html! {
        section.panel #groups {
            h2 { "Groups" }
            (error_line(error))
            @if counts.is_empty() {
                p.help { "No groups yet. Pick or type one when you edit a countdown." }
            }
            ul.group-list {
                @for (name, count) in counts { (group_row(name, *count)) }
            }
            @if !counts.is_empty() {
                p.help { "Rename to an existing name to merge. Delete keeps the countdowns." }
            }
        }
    }
}

fn group_row(name: &str, count: usize) -> Markup {
    let noun = if count == 1 {
        "Countdown"
    } else {
        "Countdowns"
    };
    html! {
        li {
            form method="post" action="/groups/rename" hx-post="/groups/rename" hx-trigger="change"
                hx-target="#groups" hx-select="#groups" hx-swap="outerHTML" {
                input type="hidden" name="from" value=(name);
                input type="text" name="to" value=(name) maxlength="40" aria-label={ "Rename " (name) };
            }
            span.count { (count) " " (noun) }
            form method="post" action="/groups/delete"
                data-confirm={ "Delete the group \"" (name) "\"? Its countdowns stay, ungrouped." } {
                input type="hidden" name="name" value=(name);
                button.plain.small type="submit" title={ "Delete " (name) } { "Delete" }
            }
        }
    }
}

#[derive(Deserialize)]
pub struct RenameForm {
    from: String,
    to: String,
}

#[derive(Deserialize)]
pub struct DeleteForm {
    name: String,
}

/// `POST /groups/rename`.
pub async fn rename(State(app): State<AppState>, Form(form): Form<RenameForm>) -> Response {
    match app.rename_group(&form.from, &form.to) {
        Ok(_) => Redirect::to(BACK).into_response(),
        Err(err) => rerender(err, |message| {
            Ok(page(
                "Settings",
                "/settings",
                section(&app.group_counts()?, Some(message)),
            ))
        }),
    }
}

/// `POST /groups/delete`.
pub async fn delete(
    State(app): State<AppState>,
    Form(form): Form<DeleteForm>,
) -> Result<Redirect, WebError> {
    app.delete_group(&form.name)?;
    Ok(Redirect::to(BACK))
}
