//! The theme the pages use. The web layer owns the list of themes and
//! their colours; the app only stores which one was chosen.

use super::{App, AppError, AppResult};

const THEME_KEY: &str = "theme";
const CLOCK_KEY: &str = "clock.hours";
const FONT_KEY: &str = "font";
/// The UI font before one is chosen.
pub const DEFAULT_FONT: &str = "plex";
/// The theme before one is chosen: light or dark, as the system says.
pub const SYSTEM_THEME: &str = "system";

impl App {
    /// Whether the clock banner shows 12-hour time (24-hour by default).
    pub fn clock_12h(&self) -> AppResult<bool> {
        Ok(self.db().setting(CLOCK_KEY)?.as_deref() == Some("12"))
    }

    /// Saves the clock style: `"12"` or `"24"` hours.
    pub fn set_clock_hours(&self, hours: &str) -> AppResult<()> {
        let value = match hours {
            "12" => Some("12"),
            "24" => None,
            _ => return Err(AppError::invalid("the clock shows 12 or 24 hours")),
        };
        Ok(self.db().set_setting(CLOCK_KEY, value)?)
    }

    /// The chosen theme's id, or `system`.
    pub fn theme(&self) -> AppResult<String> {
        Ok(self
            .db()
            .setting(THEME_KEY)?
            .unwrap_or_else(|| SYSTEM_THEME.to_string()))
    }

    /// Saves the theme. `known` is every valid theme id.
    pub fn set_theme(&self, id: &str, known: &[&str]) -> AppResult<()> {
        if !known.contains(&id) {
            return Err(AppError::invalid(format!("unknown theme \"{id}\"")));
        }
        let value = (id != SYSTEM_THEME).then_some(id);
        Ok(self.db().set_setting(THEME_KEY, value)?)
    }

    /// The chosen UI font's id (IBM Plex by default).
    pub fn font(&self) -> AppResult<String> {
        Ok(self
            .db()
            .setting(FONT_KEY)?
            .unwrap_or_else(|| DEFAULT_FONT.to_string()))
    }

    /// Saves the UI font. `known` is every valid font id.
    pub fn set_font(&self, id: &str, known: &[&str]) -> AppResult<()> {
        if !known.contains(&id) {
            return Err(AppError::invalid(format!("unknown font \"{id}\"")));
        }
        let value = (id != DEFAULT_FONT).then_some(id);
        Ok(self.db().set_setting(FONT_KEY, value)?)
    }
}
