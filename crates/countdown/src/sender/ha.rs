//! Home Assistant, through a webhook. Each alert is posted to the hook;
//! an automation in Home Assistant decides who gets it and how.

use super::http::{classify_response, client};
use super::{Message, SendFuture, Sender};
use serde_json::{Value, json};

/// Where to reach Home Assistant.
pub struct HaConfig {
    /// e.g. `http://homeassistant.internal:8123/api/webhook/countdown-7f3a`.
    /// The webhook ID is the secret: never logged.
    pub webhook_url: String,
}

/// Posts alerts to a Home Assistant webhook.
pub struct HaSender {
    client: reqwest::Client,
    url: String,
}

impl HaSender {
    /// A sender for `config`.
    pub fn new(config: HaConfig) -> HaSender {
        HaSender {
            client: client(),
            url: config.webhook_url,
        }
    }
}

impl Sender for HaSender {
    fn send<'a>(&'a self, message: &'a Message) -> SendFuture<'a> {
        Box::pin(async move {
            let request = self.client.post(&self.url).json(&payload(message));
            let secrets = [self.url.as_str(), webhook_id(&self.url)];
            classify_response("Home Assistant", request.send().await, &secrets).await
        })
    }
}

/// The last path part of the hook URL: the webhook ID.
fn webhook_id(url: &str) -> &str {
    url.trim_end_matches('/').rsplit('/').next().unwrap_or(url)
}

/// What the automation gets as `trigger.json`: `url` opens the entry,
/// `link` is the entry's first URL (or null).
fn payload(message: &Message) -> Value {
    json!({
        "title": message.title,
        "message": message.body,
        "url": message.open_url,
        "link": message.extra_url,
        "high_priority": message.high_priority,
    })
}
