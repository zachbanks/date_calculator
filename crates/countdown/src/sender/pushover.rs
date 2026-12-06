//! Pushover, through its message API.

use super::http::{client, outcome};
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
    pub fn new(config: PushoverConfig) -> PushoverSender {
        let base = config.base_url.trim_end_matches('/');
        PushoverSender {
            client: client(),
            url: format!("{base}/1/messages.json"),
            token: config.token,
            user: config.user,
        }
    }
}

impl Sender for PushoverSender {
    fn send<'a>(&'a self, message: &'a Message) -> SendFuture<'a> {
        Box::pin(async move {
            let text = match &message.extra_url {
                Some(extra) => format!("{}\n{extra}", message.body),
                None => message.body.clone(),
            };
            // 1 is high priority; emergency (2) is out of scope.
            let priority = if message.high_priority { "1" } else { "0" };
            let form = [
                ("token", self.token.as_str()),
                ("user", self.user.as_str()),
                ("title", message.title.as_str()),
                ("message", text.as_str()),
                ("url", message.open_url.as_str()),
                ("url_title", "Open in Countdown"),
                ("priority", priority),
            ];
            let request = self.client.post(&self.url).form(&form);
            outcome("Pushover", request.send().await).await
        })
    }
}
