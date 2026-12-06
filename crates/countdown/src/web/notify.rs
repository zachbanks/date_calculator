//! The Notifications part of the Settings page: Home Assistant and
//! Pushover details, a Clear box per channel and a Send Test button.
//! Saved secrets are never rendered: a saved one shows as masked ghost
//! text. Send Test uses the keys as typed, before Save.

use super::AppState;
use crate::app::{NotifyInput, NotifyView, SecretChange, Source};
use crate::model::Channel;
use crate::sender::SendOutcome;
use axum::extract::{Form, Path, State};
use axum::response::{IntoResponse, Redirect, Response};
use maud::{Markup, html};
use serde::Deserialize;

/// The Notifications form, as typed. Blank secret fields keep the
/// saved secret; a ticked Clear box removes the channel's secrets. An
/// absent plain field keeps the saved value.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct NotifyForm {
    ha_url: Option<String>,
    ha_service: Option<String>,
    ha_token: String,
    ha_clear: Option<String>,
    pushover_token: String,
    pushover_user: String,
    pushover_clear: Option<String>,
}

impl NotifyForm {
    fn into_input(self) -> NotifyInput {
        let secret = |value: String, clear: bool| match (clear, value.trim().is_empty()) {
            (true, _) => SecretChange::Clear,
            (false, true) => SecretChange::Keep,
            (false, false) => SecretChange::Set(value),
        };
        let pushover_clear = self.pushover_clear.is_some();
        NotifyInput {
            ha_url: self.ha_url,
            ha_service: self.ha_service,
            ha_token: secret(self.ha_token, self.ha_clear.is_some()),
            pushover_token: secret(self.pushover_token, pushover_clear),
            pushover_user: secret(self.pushover_user, pushover_clear),
        }
    }
}

/// Saves the form; on error, the Settings page again with the message.
pub async fn save(State(app): State<AppState>, Form(form): Form<NotifyForm>) -> Response {
    match app.update_notify(form.into_input()) {
        Ok(_) => Redirect::to("/settings").into_response(),
        Err(err) => super::rerender(err, |message| {
            super::manage::settings_markup(&app, None, Some(message))
        }),
    }
}

/// Sends a test message with the form as typed (unsaved keys work);
/// returns the result line for htmx.
pub async fn test(
    State(app): State<AppState>,
    Path(channel): Path<String>,
    Form(form): Form<NotifyForm>,
) -> Markup {
    let channel = match channel.as_str() {
        "ha" => Channel::Ha,
        "pushover" => Channel::Pushover,
        _ => return html! { span.test-result.failed { "Unknown Channel" } },
    };
    match app.test_unsaved(channel, form.into_input()).await {
        SendOutcome::Sent => html! { span.test-result.sent { "Sent. Check your phone." } },
        SendOutcome::Permanent(e) if e == "not set up" => {
            html! { span.test-result.failed { "Not Set Up" } }
        }
        SendOutcome::Retryable(e) | SendOutcome::Permanent(e) => {
            html! { span.test-result.failed { "Failed: " (e) } }
        }
    }
}

/// The Notifications section.
pub fn section(view: &NotifyView, error: Option<&str>) -> Markup {
    html! {
        section.panel #notifications {
            h2 { "Notifications" }
            (super::layout::error_line(error))
            form.stack method="post" action="/settings/notifications" {
                fieldset {
                    legend { "Home Assistant " (ready(view.ha_ready)) }
                    (plain("URL", "ha_url", &view.ha_url, &view.ha_url_default))
                    (plain("Notify Service", "ha_service", &view.ha_service,
                        &view.ha_service_default))
                    (secret("Long-Lived Access Token", "ha_token", view.ha_token))
                    (clear_box("ha_clear", view.ha_token == Source::Saved))
                    (test_button("ha"))
                }
                fieldset {
                    legend { "Pushover " (ready(view.pushover_ready)) }
                    (secret("App Token", "pushover_token", view.pushover_token))
                    (secret("User Key", "pushover_user", view.pushover_user))
                    (clear_box("pushover_clear", view.pushover_token == Source::Saved))
                    (test_button("pushover"))
                }
                button type="submit" { "Save Notifications" }
            }
        }
    }
}

fn ready(on: bool) -> Markup {
    html! {
        @if on { span.chip.sent { "On" } } @else { span.chip.pending { "Off" } }
    }
}

fn plain(label: &str, name: &str, value: &str, default: &str) -> Markup {
    html! {
        label { (label)
            input type="text" name=(name) value=(value) placeholder=(default)
                autocomplete="off" spellcheck="false";
        }
    }
}

fn secret(label: &str, name: &str, source: Source) -> Markup {
    let hint = match source {
        Source::Saved => "••••••••",
        Source::Environment => "Set by the server environment. Type to override.",
        Source::Unset => "Not Set",
    };
    html! {
        label { (label)
            input type="password" name=(name) value="" placeholder=(hint)
                autocomplete="off" spellcheck="false";
        }
    }
}

fn clear_box(name: &str, saved: bool) -> Markup {
    html! {
        @if saved {
            label.inline { input type="checkbox" name=(name); " Clear the Saved Keys" }
        }
    }
}

fn test_button(channel: &str) -> Markup {
    let target = format!("#test-{channel}");
    html! {
        div.test-row {
            button.secondary type="button" hx-post={ "/settings/notifications/test/" (channel) }
                hx-include="closest form" hx-target=(target) hx-swap="innerHTML" { "Send Test" }
            span id={ "test-" (channel) } {}
        }
    }
}
