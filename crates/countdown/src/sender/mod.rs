//! Delivering an alert to one channel.

mod config;
mod ha;
mod http;
mod pushover;

pub use config::{DEFAULT_HA_SERVICE, DEFAULT_HA_URL, NotifyConfig, PUSHOVER_API, build};
pub use ha::{HaConfig, HaSender};
pub use pushover::{PushoverConfig, PushoverSender};

use crate::model::Channel;
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

/// One push notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    /// e.g. "Dentist recall: 7 days" or "Dentist recall is today".
    pub title: String,
    /// The date in home-zone form.
    pub body: String,
    /// Opens the entry in the web app.
    pub open_url: String,
    /// The entry's first URL, offered as a second action.
    pub extra_url: Option<String>,
    pub high_priority: bool,
}

/// What happened when a message was sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SendOutcome {
    Sent,
    /// Worth trying again (network error, 5xx, rate limit).
    Retryable(String),
    /// Trying again won't help (bad token, bad request).
    Permanent(String),
}

pub type SendFuture<'a> = Pin<Box<dyn Future<Output = SendOutcome> + Send + 'a>>;

/// Delivers messages to one channel.
pub trait Sender: Send + Sync {
    fn send<'a>(&'a self, message: &'a Message) -> SendFuture<'a>;
}

/// The configured sender for each channel.
pub type Senders = HashMap<Channel, Arc<dyn Sender>>;

/// A sender that records messages instead of delivering them. Outcomes
/// can be queued to simulate failures; with none queued it reports
/// success.
#[derive(Default)]
pub struct RecordingSender {
    sent: Mutex<Vec<Message>>,
    outcomes: Mutex<VecDeque<SendOutcome>>,
}

impl RecordingSender {
    pub fn new() -> Arc<RecordingSender> {
        Arc::new(RecordingSender::default())
    }

    /// Every message passed to `send`, including failed attempts.
    pub fn messages(&self) -> Vec<Message> {
        self.sent.lock().expect("sender lock").clone()
    }

    pub fn titles(&self) -> Vec<String> {
        self.messages().into_iter().map(|m| m.title).collect()
    }

    /// The next `send` calls return these outcomes, in order.
    pub fn queue(&self, outcomes: impl IntoIterator<Item = SendOutcome>) {
        self.outcomes.lock().expect("sender lock").extend(outcomes);
    }
}

impl Sender for RecordingSender {
    fn send<'a>(&'a self, message: &'a Message) -> SendFuture<'a> {
        self.sent.lock().expect("sender lock").push(message.clone());
        let outcome = self
            .outcomes
            .lock()
            .expect("sender lock")
            .pop_front()
            .unwrap_or(SendOutcome::Sent);
        Box::pin(async move { outcome })
    }
}
