//! Pushover, through its message API.

use super::http::{classify_response, client, endpoint};
use super::{Message, SendFuture, Sender};

/// Pushover's API and the keys to use it.
pub struct PushoverConfig {
    /// `https://api.pushover.net` outside tests.
    pub base_url: String,
    /// The application token. Never logged.
    pub token: String,
    /// The user (or group) key. Never logged.
    pub user: String,
}

/// Sends alerts to Pushover. The message URL opens the entry; the
/// entry's first URL goes in the text, where Pushover makes it a link.
pub struct PushoverSender {
    client: reqwest::Client,
    url: String,
    token: String,
    user: String,
}

impl PushoverSender {
    /// A sender for `config`.
    pub fn new(config: PushoverConfig) -> PushoverSender {
        PushoverSender {
            client: client(),
            url: endpoint(&config.base_url, "/1/messages.json"),
            token: config.token,
            user: config.user,
        }
    }

    /// The message API fields. Priority 1 is high; emergency (2) is
    /// out of scope.
    fn form(&self, message: &Message) -> Vec<(&'static str, String)> {
        let text = match &message.extra_url {
            Some(extra) => format!("{}\n{extra}", message.body),
            None => message.body.clone(),
        };
        let priority = if message.high_priority { "1" } else { "0" };
        vec![
            ("token", self.token.clone()),
            ("user", self.user.clone()),
            ("title", message.title.clone()),
            ("message", text),
            ("url", message.open_url.clone()),
            ("url_title", "Open in Countdown".into()),
            ("priority", priority.into()),
        ]
    }
}

impl Sender for PushoverSender {
    fn send<'a>(&'a self, message: &'a Message) -> SendFuture<'a> {
        Box::pin(async move {
            let request = self.client.post(&self.url).form(&self.form(message));
            let secrets = [self.token.as_str(), self.user.as_str()];
            classify_response("Pushover", request.send().await, &secrets).await
        })
    }
}
