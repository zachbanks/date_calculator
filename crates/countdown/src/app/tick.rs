//! The scheduler tick: send what is due, roll finished occurrences.

use super::{App, AppResult};
use crate::model::{Alert, AlertStatus};
use crate::schedule::{self, Due, TRASH_KEEP, classify, effective, record_outcome, refresh_all};
use crate::sender::SendOutcome;
use chrono::{DateTime, Utc};

impl App {
    /// Does everything that is due at the clock's current time: purge
    /// old trash, send (or mark missed) due alerts, and roll finished
    /// occurrences. Returns when there is next work to do.
    pub async fn tick(&self) -> AppResult<Option<DateTime<Utc>>> {
        let mut planned = self.tick_lock.lock().await;
        let now = self.now();
        let due = {
            let db = self.db();
            db.purge_trash(now - TRASH_KEEP)?;
            db.due_alerts(now)?
        };
        for alert in due {
            self.deliver(alert, now).await?;
        }
        let db = self.db();
        if !*planned {
            // After an upgrade, re-plan every entry's alerts so migrated
            // alert lists apply. Done after delivery, so nothing already
            // due is dropped by an entry moving to Done first.
            refresh_all(&db, now)?;
            *planned = true;
        }
        let settings = db.settings()?;
        schedule::roll_finished(&db, &settings, now)?;
        Ok(schedule::next_wake(&db, &settings)?)
    }

    /// Sends one due alert (or marks it missed) and records the outcome.
    async fn deliver(&self, mut alert: Alert, now: DateTime<Utc>) -> AppResult<()> {
        let (entry, eff, settings) = {
            let db = self.db();
            let Some(entry) = db.entry(alert.entry_id)? else {
                return Ok(());
            };
            let settings = db.settings()?;
            (entry.clone(), effective(&db, &entry, &settings)?, settings)
        };
        match classify(&alert, now) {
            Due::Missed => alert.status = AlertStatus::Missed,
            Due::Send { late } => {
                alert.late = late;
                let message =
                    schedule::message(&entry, &eff, &alert, &settings, &self.config.public_url);
                let outcome = match self.sender(alert.channel) {
                    Some(sender) => {
                        let outcome = sender.send(&message).await;
                        self.record_send(alert.channel, &outcome);
                        outcome
                    }
                    None => SendOutcome::Permanent(format!(
                        "{} is not configured on the server",
                        alert.channel.display_name()
                    )),
                };
                if let SendOutcome::Retryable(e) | SendOutcome::Permanent(e) = &outcome {
                    tracing::warn!(entry = entry.id, channel = %alert.channel, "send failed: {e}");
                }
                record_outcome(&mut alert, outcome, now);
            }
        }
        Ok(self.db().update_alert(&alert)?)
    }
}
