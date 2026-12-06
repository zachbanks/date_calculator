//! Home Assistant mobile-app push, through HA's REST API.

use super::http::{classify_response, client, endpoint};
use super::{Message, SendFuture, Sender};
use serde_json::{Value, json};

/// Where and how to reach Home Assistant.
pub struct HaConfig {
    /// e.g. `http://homeassistant.internal`.
    pub base_url: String,
    /// A long-lived access token. Never logged.
    pub token: String,
    /// The notify service, e.g. `mobile_app_zach_iphone`.
    pub service: String,
}

/// Sends alerts to the HA companion app. A tap opens the entry; the
/// entry's first URL is a second action.
pub struct HaSender {
    client: reqwest::Client,
    url: String,
    token: String,
}

impl HaSender {
    /// A sender for `config`. The service may be given with or without
    /// its `notify.` domain.
    pub fn new(config: HaConfig) -> HaSender {
        let service = config.service.trim_start_matches("notify.");
        let path = format!("/api/services/notify/{service}");
        HaSender {
            client: client(),
            url: endpoint(&config.base_url, &path),
            token: config.token,
        }
    }
}

impl Sender for HaSender {
    fn send<'a>(&'a self, message: &'a Message) -> SendFuture<'a> {
        Box::pin(async move {
            let request = self
                .client
                .post(&self.url)
                .bearer_auth(&self.token)
                .json(&payload(message));
            let secrets = [self.token.as_str()];
            classify_response("Home Assistant", request.send().await, &secrets).await
        })
    }
}

/// The notify service data. `url` is the iOS tap action and
/// `clickAction` the Android one; high priority breaks through Focus
/// on iOS and Doze on Android.
fn payload(message: &Message) -> Value {
    let mut data = json!({
        "url": message.open_url,
        "clickAction": message.open_url,
    });
    if let Some(extra) = &message.extra_url {
        data["actions"] = json!([{ "action": "URI", "title": "Open link", "uri": extra }]);
    }
    if message.high_priority {
        data["push"] = json!({ "interruption-level": "time-sensitive" });
        data["priority"] = json!("high");
        data["ttl"] = json!(0);
    }
    json!({ "title": message.title, "message": message.body, "data": data })
}
