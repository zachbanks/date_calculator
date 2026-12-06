//! A custom order for the active cards, set by dragging them. Saved as
//! a list of entry ids; entries not in it (new ones) come first, by date.

use super::{App, AppError, AppResult};
use crate::store::Store;
use crate::view::EntryView;

const ORDER_KEY: &str = "card_order";

impl App {
    /// Saves the order of the active cards: entry ids, first to last.
    pub fn set_card_order(&self, ids: &str) -> AppResult<()> {
        let parsed = parse(ids)
            .ok_or_else(|| AppError::invalid("the order must be entry ids separated by commas"))?;
        let text = parsed
            .iter()
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(",");
        Ok(self.db().set_setting(ORDER_KEY, Some(&text))?)
    }

    /// Back to soonest first.
    pub fn reset_card_order(&self) -> AppResult<()> {
        Ok(self.db().set_setting(ORDER_KEY, None)?)
    }

    /// Whether the cards follow a custom order.
    pub fn has_card_order(&self) -> AppResult<bool> {
        Ok(self.db().setting(ORDER_KEY)?.is_some())
    }
}

/// Puts date-sorted `views` in the saved order, if there is one.
pub(super) fn apply(db: &Store, views: &mut [EntryView]) -> AppResult<()> {
    let Some(order) = db.setting(ORDER_KEY)?.as_deref().and_then(parse) else {
        return Ok(());
    };
    views.sort_by_key(|v| order.iter().position(|id| *id == v.id).map_or(0, |i| i + 1));
    Ok(())
}

fn parse(ids: &str) -> Option<Vec<i64>> {
    ids.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.parse().ok())
        .collect()
}
