//! The calendar feed's secret link and contents.

use super::{App, AppError, AppResult};
use crate::model::EntryState;
use crate::schedule::effective;
use std::io::Read;

const TOKEN_KEY: &str = "calendar.token";

impl App {
    /// The feed's secret token; made on first use.
    pub fn calendar_token(&self) -> AppResult<String> {
        let db = self.db();
        if let Some(token) = db.setting(TOKEN_KEY)? {
            return Ok(token);
        }
        let token = new_token()?;
        db.set_setting(TOKEN_KEY, Some(&token))?;
        Ok(token)
    }

    /// Replaces the token, so the old link stops working.
    pub fn reset_calendar_token(&self) -> AppResult<String> {
        self.db().set_setting(TOKEN_KEY, None)?;
        self.calendar_token()
    }

    /// The iCalendar feed, if `token` is the current one.
    pub fn calendar_feed(&self, token: &str) -> AppResult<String> {
        let current = self.calendar_token()?;
        if !same(token.as_bytes(), current.as_bytes()) {
            return Err(AppError::not_found("calendar"));
        }
        let db = self.db();
        let settings = db.settings()?;
        let mut entries = Vec::new();
        for state in [EntryState::Active, EntryState::Done] {
            for entry in db.entries(state)? {
                let eff = effective(&db, &entry, &settings)?;
                entries.push((entry, eff));
            }
        }
        Ok(crate::calendar::render(
            &entries,
            settings.home_zone,
            &self.config.public_url,
            self.now(),
        ))
    }
}

/// 32 random hex digits from the OS.
fn new_token() -> AppResult<String> {
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|e| {
            tracing::error!("can't read /dev/urandom: {e}");
            AppError::new("internal", "internal error; see the server log")
        })?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Compares in time that doesn't depend on where the bytes differ.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |acc, (x, y)| acc | (x ^ y)) == 0
}
