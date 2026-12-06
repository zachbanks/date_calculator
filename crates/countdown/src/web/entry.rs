//! The entry page: details, alerts, the edit form and state actions.

use super::layout::{error_line, offsets_help, page};
use super::manage::channel_list;
use super::{AppState, WebError, WebResult};
use crate::app::{EntryInput, TemplateView};
use crate::model::EntryState;
use crate::view::EntryView;
use axum::extract::{Form, Path, State};
use axum::response::{IntoResponse, Redirect, Response};
use maud::{Markup, html};
use serde::Deserialize;

/// The edit form's fields, as typed. Absent fields are left alone; a
/// blank override follows the template.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct EntryForm {
    title: Option<String>,
    date: Option<String>,
    note: Option<String>,
    /// One URL per line.
    urls: Option<String>,
    template: Option<String>,
    color: Option<String>,
    offsets: Option<String>,
    /// "ha,pushover"; blank follows the template; "none" sends nothing.
    channels: Option<String>,
    priority: Option<String>,
    /// "", "yes" or "no".
    repeats: Option<String>,
}

/// `None` for a blank value (follow the template).
fn blank_none(v: Option<String>) -> Option<Option<String>> {
    v.map(|s| Some(s.trim().to_string()).filter(|s| !s.is_empty()))
}

impl EntryForm {
    /// The form filled from an entry: overrides only, so blanks keep
    /// following the template.
    fn from_view(e: &EntryView) -> EntryForm {
        let o = &e.overrides;
        EntryForm {
            title: Some(e.title.clone()),
            date: Some(e.date_text.clone()),
            note: Some(e.note.clone()),
            urls: Some(e.urls.join("\n")),
            template: e.template.clone(),
            color: e.color.clone().filter(|_| o.color),
            offsets: o.offsets.then(|| e.offsets.join(",")),
            channels: o.channels.then(|| channel_list(&e.channels)),
            priority: o.priority.then(|| e.priority.to_string()),
            repeats: o
                .repeats_yearly
                .then(|| if e.repeats_yearly { "yes" } else { "no" }.to_string()),
        }
    }

    /// The change to apply. The date is sent only when it changed, so
    /// other edits don't restart a yearly entry.
    fn into_input(self, current_date: &str) -> EntryInput {
        let channels = self.channels.map(|c| match c.trim() {
            "" => None,
            "none" => Some(String::new()),
            list => Some(list.to_string()),
        });
        EntryInput {
            line: None,
            title: self.title,
            date: self.date.filter(|d| d.trim() != current_date),
            note: self.note,
            urls: self.urls.map(|u| u.lines().map(str::to_string).collect()),
            template: blank_none(self.template),
            color: blank_none(self.color),
            offsets: blank_none(self.offsets),
            channels,
            priority: blank_none(self.priority),
            repeats_yearly: self.repeats.map(|r| match r.as_str() {
                "yes" => Some(true),
                "no" => Some(false),
                _ => None,
            }),
        }
    }
}

pub async fn show(State(app): State<AppState>, Path(id): Path<i64>) -> WebResult {
    let e = app.entry(id)?;
    let templates = app.templates()?;
    Ok(entry_page(&e, &EntryForm::from_view(&e), &templates, None))
}

pub async fn update(
    State(app): State<AppState>,
    Path(id): Path<i64>,
    Form(form): Form<EntryForm>,
) -> Response {
    let result = app
        .entry(id)
        .and_then(|e| app.update_entry(id, form.clone().into_input(&e.date_text)));
    match result {
        Ok(_) => Redirect::to(&format!("/entries/{id}")).into_response(),
        Err(err) => {
            let WebError(status, message) = err.into();
            let page = app.entry(id).and_then(|e| {
                let templates = app.templates()?;
                Ok(entry_page(&e, &form, &templates, Some(&message)))
            });
            match page {
                Ok(page) => (status, page).into_response(),
                Err(e) => WebError::from(e).into_response(),
            }
        }
    }
}

/// Trash, archive or restore, then go where the entry now lives.
pub async fn set_state(
    State(app): State<AppState>,
    Path((id, action)): Path<(i64, String)>,
) -> Result<Redirect, WebError> {
    match action.as_str() {
        "trash" => app.trash_entry(id).map(|_| Redirect::to("/")),
        "archive" => app.archive_entry(id).map(|_| Redirect::to("/")),
        "restore" => app
            .restore_entry(id)
            .map(|_| Redirect::to(&format!("/entries/{id}"))),
        _ => Err(crate::app::AppError::not_found("page")),
    }
    .map_err(WebError::from)
}

fn entry_page(
    e: &EntryView,
    form: &EntryForm,
    templates: &[TemplateView],
    error: Option<&str>,
) -> Markup {
    page(
        &e.title,
        "/",
        html! {
            (summary(e))
            (alerts(e))
            h2 { "Edit" }
            (error_line(error))
            (edit_form(e, form, templates))
            (actions(e))
        },
    )
}

fn summary(e: &EntryView) -> Markup {
    html! {
        h1 { (e.title) }
        p {
            span.num { (e.countdown.text()) } " · " (e.target.when)
            @if let Some(original) = &e.target.when_original { " (" (original) ")" }
        }
        @if !e.countdown.breakdown.is_empty() && e.countdown.breakdown != e.countdown.text() {
            p.help { (e.countdown.breakdown) }
        }
        @if !e.note.is_empty() { p { (linkify(&e.note)) } }
        @if !e.urls.is_empty() {
            ul { @for u in &e.urls { li { a href=(u) rel="noreferrer" { (u) } } } }
        }
    }
}

fn alerts(e: &EntryView) -> Markup {
    html! {
        h2 { "Alerts" }
        @if e.alerts.is_empty() { p.help { "No alerts." } }
        table {
            @for a in &e.alerts {
                tr {
                    td { span class={ "chip " (a.status.as_str()) } { (a.offset) } }
                    td { (a.label) }
                    td { (a.fire_at_home) }
                    td { (a.channel.display_name()) }
                    td {
                        (a.status.as_str())
                        @if let Some(err) = &a.last_error { span.error { " · " (err) } }
                    }
                }
            }
        }
    }
}

fn edit_form(e: &EntryView, f: &EntryForm, templates: &[TemplateView]) -> Markup {
    let val = |v: &Option<String>| v.clone().unwrap_or_default();
    html! {
        form.stack method="post" action={ "/entries/" (e.id) } {
            label { "Title" input type="text" name="title" value=(val(&f.title)); }
            label { "Date (dcalc syntax)" input type="text" name="date" value=(val(&f.date)); }
            label { "Note" textarea name="note" rows="3" { (val(&f.note)) } }
            label { "URLs (one per line)" textarea name="urls" rows="2" { (val(&f.urls)) } }
            label { "Template"
                select name="template" {
                    option value="" { "Default template" }
                    @for t in templates.iter().filter(|t| !t.is_default) {
                        option value=(t.name) selected[f.template.as_deref() == Some(&t.name)] { (t.name) }
                    }
                }
            }
            label { "Alert offsets" input type="text" name="offsets" value=(val(&f.offsets))
                placeholder={ "from template: " (e.offsets.join(",")) }; (offsets_help()) }
            label { "Channels" input type="text" name="channels" value=(val(&f.channels))
                placeholder={ "from template: " (channel_list(&e.channels)) };
                span.help { "ha, pushover, or none. Blank follows the template." } }
            label { "Color" input type="text" name="color" value=(val(&f.color)) placeholder="#3b6fe0"; }
            (choice("priority", "Priority", &val(&f.priority), &[("", "From template"), ("normal", "Normal"), ("high", "High")]))
            (choice("repeats", "Repeat yearly", &val(&f.repeats), &[("", "From template"), ("yes", "Yes"), ("no", "No")]))
            button type="submit" { "Save" }
        }
    }
}

/// A select with fixed options.
pub fn choice(name: &str, label: &str, current: &str, options: &[(&str, &str)]) -> Markup {
    html! {
        label { (label)
            select name=(name) {
                @for (value, text) in options {
                    option value=(value) selected[*value == current] { (text) }
                }
            }
        }
    }
}

fn actions(e: &EntryView) -> Markup {
    let base = format!("/entries/{}", e.id);
    html! {
        div.row style="margin-top: 1.5rem" {
            @if matches!(e.state, EntryState::Trashed | EntryState::Archived) {
                form method="post" action={ (base) "/restore" } { button type="submit" { "Restore" } }
            } @else {
                form method="post" action={ (base) "/archive" } { button.plain type="submit" { "Archive" } }
            }
            @if e.state != EntryState::Trashed {
                form method="post" action={ (base) "/trash" } { button.danger type="submit" { "Delete" } }
            }
        }
    }
}

/// Note text with http(s) links made clickable; the rest is escaped.
fn linkify(note: &str) -> Markup {
    let mut parts = Vec::new();
    let mut rest = note;
    while let Some(start) = ["https://", "http://"]
        .iter()
        .filter_map(|scheme| rest.find(scheme))
        .min()
    {
        let (before, from) = rest.split_at(start);
        let end = from.find(char::is_whitespace).unwrap_or(from.len());
        let link = from[..end].trim_end_matches(['.', ',', ')', ';', '!', '?']);
        parts.push((before, None));
        parts.push(("", Some(link)));
        rest = &from[link.len()..];
    }
    html! {
        @for (text, link) in parts {
            (text)
            @if let Some(l) = link { a href=(l) rel="noreferrer" { (l) } }
        }
        (rest)
    }
}
