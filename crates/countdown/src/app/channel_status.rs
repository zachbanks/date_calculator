//! Whether each notification channel works: the result of its last send
//! (a test or a real alert), kept until its settings change.

use super::{App, AppResult};
use crate::model::Channel;
use crate::sender::{NotifyConfig, SendOutcome};

/// What the Settings chip for a channel shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChannelStatus {
    /// Its keys are missing, so it cannot send.
    NotSetUp,
    /// Set up, with no send since its settings last changed.
    Untested,
    /// The last send went through.
    Working,
    /// The last send failed, with the error.
    Failing(String),
}

fn key(channel: Channel) -> String {
    format!("status.{}", channel.as_str())
}

impl App {
    /// The channel's status, from its live settings and its last send.
    pub fn channel_status(
        &self,
        channel: Channel,
        live: &NotifyConfig,
    ) -> AppResult<ChannelStatus> {
        if !live.is_ready(channel) {
            return Ok(ChannelStatus::NotSetUp);
        }
        Ok(match self.db().setting(&key(channel))?.as_deref() {
            Some("ok") => ChannelStatus::Working,
            Some(text) => ChannelStatus::Failing(text.trim_start_matches("failed:").to_string()),
            None => ChannelStatus::Untested,
        })
    }

    /// Keeps the result of a send on `channel`. A failure to save it is
    /// logged, not returned: the send itself already happened.
    pub(super) fn record_send(&self, channel: Channel, outcome: &SendOutcome) {
        let value = match outcome {
            SendOutcome::Sent => "ok".to_string(),
            SendOutcome::Retryable(e) | SendOutcome::Permanent(e) => format!("failed:{e}"),
        };
        if let Err(e) = self.db().set_setting(&key(channel), Some(&value)) {
            tracing::warn!(channel = %channel, "could not save the channel status: {e}");
        }
    }

    /// Forgets the last send of each channel whose settings changed.
    pub(super) fn reset_changed(
        &self,
        before: &NotifyConfig,
        after: &NotifyConfig,
    ) -> AppResult<()> {
        for channel in Channel::ALL {
            if fields(before, channel) != fields(after, channel) {
                self.db().set_setting(&key(channel), None)?;
            }
        }
        Ok(())
    }
}

/// The settings one channel sends with.
fn fields(c: &NotifyConfig, channel: Channel) -> [&Option<String>; 3] {
    match channel {
        Channel::Ha => [&c.ha_url, &c.ha_service, &c.ha_token],
        Channel::Pushover => [&c.pushover_token, &c.pushover_user, &None],
    }
}
