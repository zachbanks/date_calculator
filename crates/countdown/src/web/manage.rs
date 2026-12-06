//! The Templates and Settings pages.

use super::entry::choice;
use super::layout::{error_line, offsets_help, page};
use super::{AppState, WebError, WebResult};
use crate::app::{AppResult, SettingsInput, SettingsView, TemplateInput, TemplateView};
use crate::model::{Channel, format_channels};
use axum::extract::{Form, Path, State};
use axum::response::{IntoResponse, Redirect, Response};
use maud::{Markup, html};
use serde::Deserialize;

/// A template form, as typed. Blank channels or color follow the
/// settings; "none" sends nothing.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct TemplateForm {
    #[serde(default)]
    name: String,
    #[serde(default)]
    offsets: String,
    #[serde(default)]
    channels: String,
    #[serde(default)]
    color: String,
    #[serde(default)]
    priority: String,
    #[serde(default)]
    repeats: String,
}

impl TemplateForm {
    fn from_view(t: &TemplateView) -> TemplateForm {
        TemplateForm {
            name: t.name.clone(),
            offsets: t.offsets.join(","),
            channels: t.channels.as_deref().map(channel_list).unwrap_or_default(),
            color: t.color.clone().unwrap_or_default(),
            priority: t.priority.to_string(),
            repeats: if t.repeats_yearly { "yes" } else { "no" }.into(),
        }
    }

    fn into_input(self) -> TemplateInput {
        let optional = |s: String| Some(s.trim().to_string()).filter(|s| !s.is_empty());
        let channels = match self.channels.trim() {
            "" => None,
            "none" => Some(String::new()),
            list => Some(list.to_string()),
        };
        TemplateInput {
            name: Some(self.name),
            offsets: Some(self.offsets),
            channels: Some(channels),
            color: Some(optional(self.color)),
            priority: optional(self.priority),
            repeats_yearly: Some(self.repeats == "yes"),
        }
    }
}

/// "ha,pushover", or "none" for no channels.
pub fn channel_list(channels: &[Channel]) -> String {
    if channels.is_empty() {
        return "none".into();
    }
    format_channels(channels)
}

pub async fn list(State(app): State<AppState>) -> WebResult {
    templates_page(&app.templates()?, &TemplateForm::default(), None)
}

pub async fn create(State(app): State<AppState>, Form(form): Form<TemplateForm>) -> Response {
    let result = app.create_template(form.clone().into_input());
    after_template_change(&app, result.map(|_| ()), &form)
}

pub async fn update(
    State(app): State<AppState>,
    Path(id): Path<i64>,
    Form(form): Form<TemplateForm>,
) -> Response {
    let result = app.update_template(id, form.clone().into_input());
    after_template_change(&app, result.map(|_| ()), &form)
}

/// Make default or delete.
pub async fn act(State(app): State<AppState>, Path((id, action)): Path<(i64, String)>) -> Response {
    let result = match action.as_str() {
        "default" => app.set_default_template(id).map(|_| ()),
        "delete" => app.delete_template(id),
        _ => Err(crate::app::AppError::not_found("page")),
    };
    after_template_change(&app, result, &TemplateForm::default())
}

/// Back to the list, or the list with the error and the form as typed.
fn after_template_change(app: &AppState, result: AppResult<()>, form: &TemplateForm) -> Response {
    let Err(err) = result else {
        return Redirect::to("/templates").into_response();
    };
    let WebError(status, message) = err.into();
    match app.templates() {
        Ok(templates) => match templates_page(&templates, form, Some(&message)) {
            Ok(page) => (status, page).into_response(),
            Err(e) => e.into_response(),
        },
        Err(e) => WebError::from(e).into_response(),
    }
}

fn templates_page(
    templates: &[TemplateView],
    new: &TemplateForm,
    error: Option<&str>,
) -> WebResult {
    Ok(page(
        "Templates",
        "/templates",
        html! {
            h1 { "Templates" }
            (error_line(error))
            p.help { "Entries without a #template use the default. Changing a template re-plans the alerts of every entry that uses it." }
            @for t in templates {
                h2 { (t.name) @if t.is_default { " · default" } }
                (template_form(&format!("/templates/{}", t.id), &TemplateForm::from_view(t), "Save"))
                div.row {
                    @if !t.is_default {
                        form method="post" action={ "/templates/" (t.id) "/default" } { button.plain type="submit" { "Make default" } }
                        form method="post" action={ "/templates/" (t.id) "/delete" } { button.danger type="submit" { "Delete" } }
                    }
                }
            }
            h2 { "New template" }
            (template_form("/templates", new, "Create"))
        },
    ))
}

fn template_form(action: &str, f: &TemplateForm, submit: &str) -> Markup {
    html! {
        form.stack method="post" action=(action) {
            label { "Name" input type="text" name="name" value=(f.name); }
            label { "Alert offsets" input type="text" name="offsets" value=(f.offsets); (offsets_help()) }
            label { "Channels" input type="text" name="channels" value=(f.channels) placeholder="from settings";
                span.help { "ha, pushover, or none. Blank uses the default channels from Settings." } }
            label { "Color" input type="text" name="color" value=(f.color) placeholder="#3b6fe0"; }
            (choice("priority", "Priority", &f.priority, &[("normal", "Normal"), ("high", "High")]))
            (choice("repeats", "Repeat yearly", &f.repeats, &[("no", "No"), ("yes", "Yes")]))
            button type="submit" { (submit) }
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SettingsForm {
    #[serde(default)]
    home_zone: String,
    #[serde(default)]
    alert_time: String,
    #[serde(default)]
    default_channels: String,
}

pub async fn settings(State(app): State<AppState>) -> WebResult {
    let s = app.settings_view()?;
    let form = SettingsForm {
        home_zone: s.home_zone.clone(),
        alert_time: s.alert_time.clone(),
        default_channels: channel_list(&s.default_channels),
    };
    Ok(settings_page(&form, None))
}

pub async fn save_settings(
    State(app): State<AppState>,
    Form(form): Form<SettingsForm>,
) -> Response {
    let input = SettingsInput {
        home_zone: Some(form.home_zone.clone()),
        alert_time: Some(form.alert_time.clone()),
        default_channels: Some(match form.default_channels.trim() {
            "none" => String::new(),
            list => list.to_string(),
        }),
    };
    match app.update_settings(input) {
        Ok(SettingsView { .. }) => Redirect::to("/settings").into_response(),
        Err(err) => {
            let WebError(status, message) = err.into();
            (status, settings_page(&form, Some(&message))).into_response()
        }
    }
}

fn settings_page(f: &SettingsForm, error: Option<&str>) -> Markup {
    page(
        "Settings",
        "/settings",
        html! {
            h1 { "Settings" }
            (error_line(error))
            form.stack method="post" action="/settings" {
                label { "Home time zone (IANA)" input type="text" name="home_zone" value=(f.home_zone); }
                label { "Alert time for all-day entries (HH:MM)" input type="text" name="alert_time" value=(f.alert_time); }
                label { "Default channels" input type="text" name="default_channels" value=(f.default_channels);
                    span.help { "ha, pushover, or none." } }
                button type="submit" { "Save" }
            }
        },
    )
}
