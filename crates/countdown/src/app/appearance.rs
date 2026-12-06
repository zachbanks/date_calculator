//! The theme the pages use. The web layer owns the list of themes and
//! their colours; the app only stores which one was chosen.

use super::{App, AppError, AppResult};

const THEME_KEY: &str = "theme";
/// The theme before one is chosen: light or dark, as the system says.
pub const SYSTEM_THEME: &str = "system";

impl App {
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
}
