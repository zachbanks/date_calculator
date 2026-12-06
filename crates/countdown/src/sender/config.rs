//! Where the senders' details come from: the Settings page (saved in the
//! database) over the server environment. Secrets never leave the
//! server: views only say whether one is set.

use super::{HaConfig, HaSender, PushoverConfig, PushoverSender, Senders};
use crate::model::Channel;
use std::sync::Arc;

/// The Pushover API.
pub const PUSHOVER_API: &str = "https://api.pushover.net";

/// Sender details. `None` means "not set here".
#[derive(Clone, Default, PartialEq, Eq)]
pub struct NotifyConfig {
    /// The Home Assistant webhook URL. Its ID is a secret.
    pub ha_webhook: Option<String>,
    pub pushover_token: Option<String>,
    pub pushover_user: Option<String>,
}

/// Debug output names which fields are set, never their values.
impl std::fmt::Debug for NotifyConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NotifyConfig")
            .field("ha_webhook", &self.ha_webhook.as_ref().map(|_| "***"))
            .field(
                "pushover_token",
                &self.pushover_token.as_ref().map(|_| "***"),
            )
            .field("pushover_user", &self.pushover_user.as_ref().map(|_| "***"))
            .finish()
    }
}

impl NotifyConfig {
    /// Each field from `self`, or from `defaults` where `self` has none.
    pub fn over(&self, defaults: &NotifyConfig) -> NotifyConfig {
        let pick = |a: &Option<String>, b: &Option<String>| a.clone().or_else(|| b.clone());
        NotifyConfig {
            ha_webhook: pick(&self.ha_webhook, &defaults.ha_webhook),
            pushover_token: pick(&self.pushover_token, &defaults.pushover_token),
            pushover_user: pick(&self.pushover_user, &defaults.pushover_user),
        }
    }

    /// Whether `channel` has everything it needs to send.
    pub fn is_ready(&self, channel: Channel) -> bool {
        match channel {
            Channel::Ha => self.ha_webhook.is_some(),
            Channel::Pushover => self.pushover_token.is_some() && self.pushover_user.is_some(),
        }
    }
}

/// A sender for each channel that has its secrets.
pub fn build(config: &NotifyConfig) -> Senders {
    let mut senders = Senders::new();
    if let Some(webhook_url) = &config.ha_webhook {
        let ha = HaConfig {
            webhook_url: webhook_url.clone(),
        };
        senders.insert(Channel::Ha, Arc::new(HaSender::new(ha)));
    }
    if let (Some(token), Some(user)) = (&config.pushover_token, &config.pushover_user) {
        let pushover = PushoverConfig {
            base_url: PUSHOVER_API.into(),
            token: token.clone(),
            user: user.clone(),
        };
        senders.insert(Channel::Pushover, Arc::new(PushoverSender::new(pushover)));
    }
    senders
}
