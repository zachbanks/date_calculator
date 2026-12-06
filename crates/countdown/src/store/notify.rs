//! Single settings keys, and the saved notification settings as
//! `notify.*` keys in the settings table. The database lives on the server's private volume.

use super::{Store, StoreResult};
use crate::sender::NotifyConfig;
use rusqlite::{OptionalExtension, params};

const KEYS: [&str; 5] = [
    "notify.ha_url",
    "notify.ha_service",
    "notify.ha_token",
    "notify.pushover_token",
    "notify.pushover_user",
];

impl Store {
    /// The saved notification settings; unset fields are `None`.
    pub fn notify_config(&self) -> StoreResult<NotifyConfig> {
        let [ha_url, ha_service, ha_token, pushover_token, pushover_user] =
            KEYS.map(|key| self.setting(key));
        Ok(NotifyConfig {
            ha_url: ha_url?,
            ha_service: ha_service?,
            ha_token: ha_token?,
            pushover_token: pushover_token?,
            pushover_user: pushover_user?,
        })
    }

    /// Replaces the saved notification settings; `None` removes a key.
    pub fn save_notify_config(&self, c: &NotifyConfig) -> StoreResult<()> {
        let values = [
            &c.ha_url,
            &c.ha_service,
            &c.ha_token,
            &c.pushover_token,
            &c.pushover_user,
        ];
        for (key, value) in KEYS.iter().zip(values) {
            self.set_setting(key, value.as_deref())?;
        }
        Ok(())
    }

    /// Sets one settings key; `None` removes it.
    pub fn set_setting(&self, key: &str, value: Option<&str>) -> StoreResult<()> {
        match value {
            Some(v) => self.conn.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, v],
            )?,
            None => self
                .conn
                .execute("DELETE FROM settings WHERE key = ?1", params![key])?,
        };
        Ok(())
    }

    /// One settings key's value, if set.
    pub fn setting(&self, key: &str) -> StoreResult<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }
}
