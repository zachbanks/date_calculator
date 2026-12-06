//! The entry page: details, alerts, the edit form and state actions.

use super::color::color_field;
use super::layout::{
    alert_list_text, blank_none, breakdown, channel_list, channels_field, choice, error_line,
    offsets_help, page, repeat_field, status_chip, text_field, title_case, when,
};
use super::{AppState, WebResult, rerender};
use crate::app::{App, AppResult, EntryInput, TemplateView};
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
    /// A template name; blank follows the default template.
    template: Option<String>,
    color: Option<String>,
    offsets: Option<String>,
    /// "ha,pushover"; blank follows the template; "none" sends nothing.
    channels: Option<String>,
    priority: Option<String>,
    /// "" follows the template; "never" or a repeat ("2w").
    repeat: Option<String>,
    /// Blank is ungrouped.
    group: Option<String>,
}

impl EntryForm {
    /// The form filled from an entry: overrides only, so blanks keep
    /// following the template.
    fn from_view(entry: &EntryView) -> EntryForm {
        let overrides = &entry.overrides;
        EntryForm {
            title: Some(entry.title.clone()),
            date: Some(entry.date_text.clone()),
            note: Some(entry.note.clone()),
            urls: Some(entry.urls.join("\n")),
            template: entry.template.clone().filter(|_| overrides.template),
            color: entry.color.clone().filter(|_| overrides.color),
            offsets: overrides.offsets.then(|| alert_list_text(&entry.offsets)),
            channels: overrides.channels.then(|| channel_list(&entry.channels)),
            priority: overrides.priority.then(|| entry.priority.to_string()),
            repeat: overrides
                .repeat
                .then(|| entry.repeat.clone().unwrap_or_else(|| "never".into())),
            group: Some(entry.group.clone().unwrap_or_default()),
        }
    }

    /// The change to apply. The date is sent only when it changed, so
    /// other edits don't restart a yearly entry.
    fn into_input(self, current_date: &str) -> EntryInput {
        let inherit = |v: Option<String>| v.map(|text| blank_none(&text));
        EntryInput {
            line: None,
            title: self.title,
            date: self.date.filter(|d| d.trim() != current_date),
            note: self.note,
            urls: self.urls.map(|u| u.lines().map(str::to_string).collect()),
            template: inherit(self.template),
            color: inherit(self.color),
            offsets: inherit(self.offsets),
            channels: self.channels.map(|text| channels_field(&text)),
            priority: inherit(self.priority),
            repeat: self.repeat.map(|text| blank_none(&text)),
            repeats_yearly: None,
            group: self.group.map(Some),
        }
    }
}

/// The entry page.
pub async fn show(State(app): State<AppState>, Path(id): Path<i64>) -> WebResult {
    Ok(entry_page(&app.entry(id)?))
}

/// The edit page: the entry's form, filled from it.
pub async fn edit(State(app): State<AppState>, Path(id): Path<i64>) -> WebResult {
    let entry = app.entry(id)?;
    let choices = Choices::load(&app)?;
    Ok(edit_page(
        &entry,
        &EntryForm::from_view(&entry),
        &choices,
        None,
    ))
}

/// Saves the edit form; on error, the page again with the form as typed.
pub async fn update(
    State(app): State<AppState>,
    Path(id): Path<i64>,
    Form(form): Form<EntryForm>,
) -> Response {
    let result = app
        .entry(id)
        .and_then(|entry| app.update_entry(id, form.clone().into_input(&entry.date_text)));
    match result {
        Ok(_) => Redirect::to(&format!("/entries/{id}")).into_response(),
        Err(err) => rerender(err, |message| {
            let entry = app.entry(id)?;
            Ok(edit_page(
                &entry,
                &form,
                &Choices::load(&app)?,
                Some(message),
            ))
        }),
    }
}

/// What the buttons under an entry do.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EntryAction {
    Trash,
    Archive,
    Restore,
    /// Delete for good; only from Trash.
    Delete,
}

/// Trash, archive or restore. Trash and archive go back to the list
/// with an undo button; restore opens the entry.
pub async fn set_state(
    State(app): State<AppState>,
    Path((id, action)): Path<(i64, EntryAction)>,
) -> Result<Redirect, super::WebError> {
    let undo = format!("/?undone={id}");
    match action {
        EntryAction::Trash => app.trash_entry(id).map(|_| Redirect::to(&undo)),
        EntryAction::Archive => app.archive_entry(id).map(|_| Redirect::to(&undo)),
        EntryAction::Restore => app
            .restore_entry(id)
            .map(|_| Redirect::to(&format!("/entries/{id}"))),
        EntryAction::Delete => app.delete_trashed(id).map(|_| Redirect::to("/trash")),
    }
    .map_err(Into::into)
}

/// What the edit form offers to pick from.
struct Choices {
    templates: Vec<TemplateView>,
    groups: Vec<String>,
}

impl Choices {
    fn load(app: &App) -> AppResult<Choices> {
        Ok(Choices {
            templates: app.templates()?,
            groups: app.group_names()?,
        })
    }
}

fn entry_page(entry: &EntryView) -> Markup {
    page(
        &entry.title,
        "/",
        html! {
            div.entry-grid {
                section.panel.hero {
                    (summary(entry))
                    (actions(entry))
                }
                section.panel { (alerts(entry)) }
            }
        },
    )
}

fn edit_page(
    entry: &EntryView,
    form: &EntryForm,
    choices: &Choices,
    error: Option<&str>,
) -> Markup {
    let back = format!("/entries/{}", entry.id);
    page(
        &format!("Edit {}", entry.title),
        "/",
        html! {
            section.panel.edit-page #edit {
                a.back href=(back) { "← " (entry.title) kbd { "Esc" } }
                h1.entry-title { "Edit" }
                (error_line(error))
                (edit_form(entry, form, choices))
            }
        },
    )
}

fn summary(entry: &EntryView) -> Markup {
    let target = entry
        .target
        .instant
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    html! {
        a.back href="/" { "← Countdowns" kbd { "B" } }
        h1.entry-title { (entry.title) }
        div.when { (when(&entry.target)) }
        div.timer data-target=(target) data-all-day[!entry.target.has_time] {
            @for unit in ["Days", "Hours", "Minutes", "Seconds"] {
                div.block { span.num { "--" } span.unit { (unit) } }
            }
        }
        div.timer-caption { (title_case(&entry.countdown.text())) }
        (breakdown(&entry.countdown))
        @if !entry.note.is_empty() { p { (linkify(&entry.note)) } }
        @if !entry.urls.is_empty() {
            ul { @for url in &entry.urls { li { a href=(url) rel="noreferrer" { (url) } } } }
        }
    }
}

fn alerts(entry: &EntryView) -> Markup {
    html! {
        h2.section-label { "Alerts" }
        @if entry.alerts.is_empty() { p.help { "No alerts." } }
        table.alerts {
            @for alert in &entry.alerts {
                tr {
                    td { (status_chip(alert)) }
                    td { (title_case(&alert.label)) }
                    td { (alert.fire_at_home) }
                    td { (alert.channel.display_name()) }
                    td {
                        (alert.status.label())
                        @if let Some(err) = &alert.last_error { span.error { " · " (err) } }
                    }
                }
            }
        }
    }
}

fn edit_form(entry: &EntryView, form: &EntryForm, choices: &Choices) -> Markup {
    let value = |v: &Option<String>| v.clone().unwrap_or_default();
    let inherited_offsets = format!("From Template: {}", alert_list_text(&entry.offsets));
    let inherited_channels = format!("From Template: {}", channel_list(&entry.channels));
    html! {
        form.stack.edit-form method="post" action={ "/entries/" (entry.id) } {
            div.stack {
            (text_field("Title", "title", &value(&form.title), ""))
            (text_field("Date", "date", &value(&form.date), "12/25, next fri 9am, +30d"))
            (group_field(&value(&form.group), &choices.groups))
            label { "Note" textarea name="note" rows="3" { (value(&form.note)) } }
            label { "Links (One per Line)" textarea name="urls" rows="2" { (value(&form.urls)) } }
            }
            div.stack {
            div.two {
                (template_choice(form.template.as_deref(), &choices.templates))
                (choice("priority", "Priority", &value(&form.priority),
                    &[("", "From Template"), ("normal", "Normal"), ("high", "High")]))
            }
            (color_field(&value(&form.color), "From Template"))
            (text_field("Alerts", "offsets", &value(&form.offsets), &inherited_offsets))
            (offsets_help())
            (text_field("Channels", "channels", &value(&form.channels), &inherited_channels))
            span.help { "ha, pushover, both (ha,pushover) or none. Blank follows the template." }
            (repeat_field(&value(&form.repeat), "Blank Follows the Template"))
            }
            div.row.form-buttons {
                button type="submit" { "Save" kbd { "⌘↵" } }
                a.button.plain href={ "/entries/" (entry.id) } { "Cancel" }
            }
        }
    }
}

/// The group name, with the names in use as suggestions.
fn group_field(value: &str, names: &[String]) -> Markup {
    html! {
        label {
            "Group"
            input type="text" name="group" value=(value) placeholder="None"
                list="group-names" autocomplete="off" maxlength="40";
        }
        datalist #group-names { @for name in names { option value=(name) {} } }
    }
}

/// Every template, plus a blank choice that follows whichever template
/// is the default at the time.
fn template_choice(current: Option<&str>, templates: &[TemplateView]) -> Markup {
    html! {
        label { "Template"
            select name="template" {
                option value="" selected[current.is_none()] { "Follow the Default" }
                @for template in templates {
                    option value=(template.name) selected[current == Some(template.name.as_str())] {
                        (template.name)
                    }
                }
            }
        }
    }
}

fn actions(entry: &EntryView) -> Markup {
    let base = format!("/entries/{}", entry.id);
    let restorable = matches!(entry.state, EntryState::Trashed | EntryState::Archived);
    html! {
        div.row.actions {
            a.button href={ (base) "/edit" } { "Edit" kbd { "E" } }
            @if restorable {
                form method="post" action={ (base) "/restore" } {
                    button type="submit" { "Restore" }
                }
            } @else {
                form method="post" action={ (base) "/archive" } {
                    button.plain type="submit" { "Archive" kbd { "A" } }
                }
            }
            @if entry.state != EntryState::Trashed {
                form method="post" action={ (base) "/trash" } {
                    button.danger type="submit" { "Delete" kbd { "#" } }
                }
            } @else {
                form method="post" action={ (base) "/delete" }
                    data-confirm="Delete this entry for good? This can't be undone." {
                    button.danger type="submit" { "Delete Forever" }
                }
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
            @if let Some(href) = link { a href=(href) rel="noreferrer" { (href) } }
        }
        (rest)
    }
}
