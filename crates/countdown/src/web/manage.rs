//! The Templates and Settings pages.

use super::color::color_field;
use super::layout::{
    alert_list_text, blank_none, channel_list, channels_field, choice, error_line, offsets_help,
    page, repeat_field, text_field,
};
use super::{AppState, WebResult, notify, rerender};
use crate::app::{AppResult, SettingsInput, TemplateInput, TemplateView};
use axum::extract::{Form, Path, State};
use axum::response::{IntoResponse, Redirect, Response};
use maud::{Markup, html};
use serde::Deserialize;

/// A template form, as typed. Blank channels or color follow the
/// settings; "none" sends nothing.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct TemplateForm {
    name: String,
    offsets: String,
    channels: String,
    color: String,
    priority: String,
    /// A repeat ("2w"); blank never repeats.
    repeat: String,
}

impl TemplateForm {
    fn from_view(template: &TemplateView) -> TemplateForm {
        TemplateForm {
            name: template.name.clone(),
            offsets: alert_list_text(&template.offsets),
            channels: template
                .channels
                .as_deref()
                .map(channel_list)
                .unwrap_or_default(),
            color: template.color.clone().unwrap_or_default(),
            priority: template.priority.to_string(),
            repeat: template.repeat.clone().unwrap_or_default(),
        }
    }

    fn into_input(self) -> TemplateInput {
        TemplateInput {
            name: Some(self.name),
            offsets: Some(self.offsets),
            channels: Some(channels_field(&self.channels)),
            color: Some(blank_none(&self.color)),
            priority: blank_none(&self.priority),
            repeat: Some(self.repeat),
            repeats_yearly: None,
        }
    }
}

/// The Templates page.
pub async fn list(State(app): State<AppState>) -> WebResult {
    Ok(templates_page(
        &app.templates()?,
        &TemplateForm::default(),
        None,
    ))
}

/// Creates a template from the "New template" form.
pub async fn create(State(app): State<AppState>, Form(form): Form<TemplateForm>) -> Response {
    let result = app.create_template(form.clone().into_input());
    after_template_change(&app, result.map(|_| ()), &form)
}

/// Saves one template's form.
pub async fn update(
    State(app): State<AppState>,
    Path(id): Path<i64>,
    Form(form): Form<TemplateForm>,
) -> Response {
    let result = app.update_template(id, form.clone().into_input());
    after_template_change(&app, result.map(|_| ()), &form)
}

/// What the buttons under a template do.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TemplateAction {
    Default,
    Delete,
}

/// Makes a template the default, or deletes it.
pub async fn template_action(
    State(app): State<AppState>,
    Path((id, action)): Path<(i64, TemplateAction)>,
) -> Response {
    let result = match action {
        TemplateAction::Default => app.set_default_template(id).map(|_| ()),
        TemplateAction::Delete => app.delete_template(id),
    };
    after_template_change(&app, result, &TemplateForm::default())
}

/// Back to the list, or the list with the error and the form as typed.
fn after_template_change(app: &AppState, result: AppResult<()>, form: &TemplateForm) -> Response {
    match result {
        Ok(()) => Redirect::to("/templates").into_response(),
        Err(err) => rerender(err, |message| {
            Ok(templates_page(&app.templates()?, form, Some(message)))
        }),
    }
}

fn templates_page(templates: &[TemplateView], new: &TemplateForm, error: Option<&str>) -> Markup {
    page(
        "Templates",
        "/templates",
        html! {
            div.list-head { h1 { "Templates" } }
            (error_line(error))
            p.help {
                "Entries without a #template use the default. Changing a template "
                "re-plans the alerts of every entry that uses it."
            }
            div.panel-grid {
                @for template in templates { (template_section(template)) }
                section.panel {
                    h2 { "New Template" }
                    (template_form("/templates", new, "Create"))
                }
            }
        },
    )
}

fn template_section(template: &TemplateView) -> Markup {
    let base = format!("/templates/{}", template.id);
    html! {
        section.panel {
            h2 { (template.name) @if template.is_default { " " span.chip.sent { "Default" } } }
            (template_form(&base, &TemplateForm::from_view(template), "Save"))
            @if !template.is_default {
                div.row.actions {
                    form method="post" action={ (base) "/default" } {
                        button.plain.small type="submit" { "Make Default" }
                    }
                    form method="post" action={ (base) "/delete" } {
                        button.danger.small type="submit" { "Delete" }
                    }
                }
            }
        }
    }
}

fn template_form(action: &str, form: &TemplateForm, submit: &str) -> Markup {
    html! {
        form.stack method="post" action=(action) {
            (text_field("Name", "name", &form.name, ""))
            (text_field("Alerts", "offsets", &form.offsets, "30d,7d,1d"))
            (offsets_help())
            (text_field("Channels", "channels", &form.channels, "From Settings"))
            span.help { "ha, pushover, both (ha,pushover) or none. Blank uses Settings." }
            (color_field(&form.color, "None"))
            (choice("priority", "Priority", &form.priority,
                &[("normal", "Normal"), ("high", "High")]))
            (repeat_field(&form.repeat, "Never"))
            button type="submit" { (submit) }
        }
    }
}

/// The Settings form, as typed.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SettingsForm {
    home_zone: String,
    alert_time: String,
    /// "ha,pushover", or "none".
    default_channels: String,
}

/// The Settings page.
pub async fn settings(State(app): State<AppState>) -> WebResult {
    Ok(settings_markup(&app, None, None)?)
}

/// The Settings page with the saved values. `general` is a typed
/// General form to show again, with its error.
pub fn settings_markup(
    app: &AppState,
    general: Option<(&SettingsForm, &str)>,
    notify_error: Option<&str>,
) -> AppResult<Markup> {
    let current = app.settings_view()?;
    let saved = SettingsForm {
        home_zone: current.home_zone,
        alert_time: current.alert_time,
        default_channels: channel_list(&current.default_channels),
    };
    let (form, error) = match general {
        Some((form, error)) => (form, Some(error)),
        None => (&saved, None),
    };
    let sections = html! {
        (super::theme::section(&app.theme()?, &app.font()?, app.clock_12h()?))
        (notify::section(&app.notify_view()?, notify_error))
        (super::groups::section(&app.group_counts()?, None))
        (super::calendar::section(&app.config.public_url, &app.calendar_token()?))
    };
    Ok(settings_page(form, error, &sections))
}

/// Saves the settings; on error, the page again with the form as typed.
pub async fn save_settings(
    State(app): State<AppState>,
    Form(form): Form<SettingsForm>,
) -> Response {
    let input = SettingsInput {
        home_zone: Some(form.home_zone.clone()),
        alert_time: Some(form.alert_time.clone()),
        default_channels: Some(channels_field(&form.default_channels).unwrap_or_default()),
    };
    match app.update_settings(input) {
        Ok(_) => Redirect::to("/settings").into_response(),
        Err(err) => rerender(err, |message| {
            settings_markup(&app, Some((&form, message)), None)
        }),
    }
}

fn settings_page(form: &SettingsForm, error: Option<&str>, sections: &Markup) -> Markup {
    page(
        "Settings",
        "/settings",
        html! {
            div.list-head { h1 { "Settings" } }
            div.settings-grid {
                section.panel #general {
                    h2 { "General" }
                    (error_line(error))
                    form.stack method="post" action="/settings" hx-post="/settings" hx-trigger="change"
                        hx-target="#general" hx-select="#general" hx-swap="outerHTML" {
                        (text_field("Home Time Zone", "home_zone", &form.home_zone,
                            "America/New_York"))
                        (text_field("Alert Time for All-Day Entries", "alert_time",
                            &form.alert_time, "09:00"))
                        (text_field("Default Channels", "default_channels",
                            &form.default_channels, "ha"))
                        span.help { "ha, pushover, both (ha,pushover), or none." }
                    }
                }
                (sections)
            }
        },
    )
}
