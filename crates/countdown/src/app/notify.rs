//! Notification settings: saved sender details over the server
//! environment, applied to the live senders as soon as they change.

use super::{App, AppError, AppResult, ChannelStatus};
use crate::model::Channel;
use crate::sender::{self, Message, NotifyConfig, SendOutcome, Sender};
use std::sync::Arc;

/// A changed secret: keep the saved one, replace it, or remove it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SecretChange {
    #[default]
    Keep,
    Set(String),
    Clear,
}

/// Changes from the Settings page. Plain fields replace the saved value
/// (blank removes it, so the server default applies; `None` keeps it).
#[derive(Clone, Debug, Default)]
pub struct NotifyInput {
    pub ha_url: Option<String>,
    pub ha_service: Option<String>,
    pub ha_token: SecretChange,
    pub pushover_token: SecretChange,
    pub pushover_user: SecretChange,
}

/// Where a value comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Saved,
    Environment,
    Unset,
}

/// What the Settings page may show: plain values, and for each secret
/// only where it comes from.
#[derive(Clone, Debug)]
pub struct NotifyView {
    pub ha_url: String,
    pub ha_service: String,
    pub ha_url_default: String,
    pub ha_service_default: String,
    pub ha_token: Source,
    pub pushover_token: Source,
    pub pushover_user: Source,
    pub ha_status: ChannelStatus,
    pub pushover_status: ChannelStatus,
}

impl App {
    /// Builds the senders from the saved settings over `env`, and keeps
    /// `env` so later saves rebuild them the same way.
    pub fn with_configured_senders(mut self, env: NotifyConfig) -> AppResult<App> {
        self.env_notify = Some(env);
        self.rebuild_senders()?;
        Ok(self)
    }

    /// The sender for `channel`, if it is configured.
    pub(super) fn sender(&self, channel: Channel) -> Option<Arc<dyn Sender>> {
        let senders = self.senders.read().unwrap_or_else(|e| e.into_inner());
        senders.get(&channel).cloned()
    }

    fn rebuild_senders(&self) -> AppResult<()> {
        let Some(env) = &self.env_notify else {
            return Ok(());
        };
        let config = self.db().notify_config()?.over(env);
        *self.senders.write().unwrap_or_else(|e| e.into_inner()) = sender::build(&config);
        for channel in Channel::ALL {
            let state = if config.is_ready(channel) {
                "on"
            } else {
                "off"
            };
            tracing::info!("channel {}: {state}", channel.as_str());
        }
        Ok(())
    }

    /// The notification settings, without secret values.
    pub fn notify_view(&self) -> AppResult<NotifyView> {
        let saved = self.db().notify_config()?;
        let env = self.env_notify.clone().unwrap_or_default();
        let source = |s: &Option<String>, e: &Option<String>| match (s, e) {
            (Some(_), _) => Source::Saved,
            (None, Some(_)) => Source::Environment,
            (None, None) => Source::Unset,
        };
        let live = saved.over(&env);
        Ok(NotifyView {
            ha_url: saved.ha_url.clone().unwrap_or_default(),
            ha_service: saved.ha_service.clone().unwrap_or_default(),
            ha_url_default: env.ha_url.clone().unwrap_or(sender::DEFAULT_HA_URL.into()),
            ha_service_default: env
                .ha_service
                .clone()
                .unwrap_or(sender::DEFAULT_HA_SERVICE.into()),
            ha_token: source(&saved.ha_token, &env.ha_token),
            pushover_token: source(&saved.pushover_token, &env.pushover_token),
            pushover_user: source(&saved.pushover_user, &env.pushover_user),
            ha_status: self.channel_status(Channel::Ha, &live)?,
            pushover_status: self.channel_status(Channel::Pushover, &live)?,
        })
    }

    /// Saves the notification settings and applies them right away.
    pub fn update_notify(&self, input: NotifyInput) -> AppResult<NotifyView> {
        let env = self.env_notify.clone().unwrap_or_default();
        let before = self.db().notify_config()?.over(&env);
        let after = self.saved_with(input)?;
        check(&after.over(&env))?;
        self.db().save_notify_config(&after)?;
        self.reset_changed(&before, &after.over(&env))?;
        self.rebuild_senders()?;
        self.notify_view()
    }

    /// The saved settings with `input` applied, not saved.
    fn saved_with(&self, input: NotifyInput) -> AppResult<NotifyConfig> {
        let mut c = self.db().notify_config()?;
        if let Some(url) = input.ha_url {
            c.ha_url = non_blank(&url);
        }
        if let Some(service) = input.ha_service {
            c.ha_service = non_blank(&service);
        }
        apply(&mut c.ha_token, input.ha_token);
        apply(&mut c.pushover_token, input.pushover_token);
        apply(&mut c.pushover_user, input.pushover_user);
        Ok(c)
    }

    /// Sends a test message on `channel` using the form as typed: typed
    /// keys win, blank ones use the saved keys. Nothing is saved.
    pub async fn test_unsaved(&self, channel: Channel, input: NotifyInput) -> SendOutcome {
        let Some(env) = self.env_notify.clone() else {
            return self.test_channel(channel).await;
        };
        let config = match self.saved_with(input) {
            Ok(c) => c.over(&env),
            Err(e) => return SendOutcome::Permanent(e.message),
        };
        match sender::build(&config).get(&channel) {
            Some(sender) => {
                let outcome = sender.send(&self.test_message(channel)).await;
                self.record_send(channel, &outcome);
                outcome
            }
            None => SendOutcome::Permanent("not set up".into()),
        }
    }

    /// Sends a test message on `channel`.
    pub async fn test_channel(&self, channel: Channel) -> SendOutcome {
        let Some(sender) = self.sender(channel) else {
            return SendOutcome::Permanent("not set up".into());
        };
        let outcome = sender.send(&self.test_message(channel)).await;
        self.record_send(channel, &outcome);
        outcome
    }

    fn test_message(&self, channel: Channel) -> Message {
        Message {
            title: "Countdown Test".into(),
            body: format!("{} notifications work.", channel.display_name()),
            open_url: self.config.public_url.clone(),
            extra_url: None,
            high_priority: false,
        }
    }
}

fn non_blank(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

fn apply(slot: &mut Option<String>, change: SecretChange) {
    match change {
        SecretChange::Keep => {}
        SecretChange::Set(v) => *slot = non_blank(&v).or(slot.take()),
        SecretChange::Clear => *slot = None,
    }
}

/// Settings save one field at a time, so half a Pushover pair is fine:
/// the channel stays off until both are set.
fn check(c: &NotifyConfig) -> AppResult<()> {
    for url in [&c.ha_url].into_iter().flatten() {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err(AppError::invalid(
                "The Home Assistant URL must start with http:// or https://.",
            ));
        }
    }
    Ok(())
}
