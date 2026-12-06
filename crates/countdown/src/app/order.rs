//! How the active cards are sorted: soonest first, latest first, or a
//! custom order set by dragging. The custom order is saved as a list of
//! entry ids and kept while a date sort is chosen; entries not in it
//! (new ones) come first, by date.

use super::{App, AppError, AppResult};
use crate::store::Store;
use crate::view::EntryView;
use std::str::FromStr;

const ORDER_KEY: &str = "card_order";
const SORT_KEY: &str = "card_sort";

/// The order of the active cards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardSort {
    /// By date, soonest first.
    Soonest,
    /// By date, latest first.
    Latest,
    /// The dragged order.
    Custom,
}

impl CardSort {
    /// Every sort, in menu order.
    pub const ALL: [CardSort; 3] = [CardSort::Soonest, CardSort::Latest, CardSort::Custom];

    /// The stored and form value.
    pub fn as_str(self) -> &'static str {
        match self {
            CardSort::Soonest => "soonest",
            CardSort::Latest => "latest",
            CardSort::Custom => "custom",
        }
    }
}

impl FromStr for CardSort {
    type Err = AppError;

    fn from_str(text: &str) -> AppResult<CardSort> {
        CardSort::ALL
            .into_iter()
            .find(|s| s.as_str() == text.trim())
            .ok_or_else(|| AppError::invalid("sort must be soonest, latest or custom"))
    }
}

impl App {
    /// Saves the custom order of the active cards (entry ids, first to
    /// last) and switches to it.
    pub fn set_card_order(&self, ids: &str) -> AppResult<()> {
        let parsed = parse(ids)
            .ok_or_else(|| AppError::invalid("the order must be entry ids separated by commas"))?;
        let text = parsed
            .iter()
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let db = self.db();
        db.set_setting(ORDER_KEY, Some(&text))?;
        Ok(db.set_setting(SORT_KEY, Some(CardSort::Custom.as_str()))?)
    }

    /// Chooses how the cards are sorted. The custom order is kept.
    pub fn set_card_sort(&self, sort: CardSort) -> AppResult<()> {
        Ok(self.db().set_setting(SORT_KEY, Some(sort.as_str()))?)
    }

    /// How the cards are sorted now.
    pub fn card_sort(&self) -> AppResult<CardSort> {
        sort(&self.db())
    }
}

/// The chosen sort. Before there was a choice, a saved order meant Custom.
fn sort(db: &Store) -> AppResult<CardSort> {
    Ok(match db.setting(SORT_KEY)? {
        Some(text) => text.parse().unwrap_or(CardSort::Soonest),
        None if db.setting(ORDER_KEY)?.is_some() => CardSort::Custom,
        None => CardSort::Soonest,
    })
}

/// Puts date-sorted (soonest first) `views` in the chosen order.
pub(super) fn apply(db: &Store, views: &mut [EntryView]) -> AppResult<()> {
    match sort(db)? {
        CardSort::Soonest => {}
        CardSort::Latest => views.reverse(),
        CardSort::Custom => {
            if let Some(order) = db.setting(ORDER_KEY)?.as_deref().and_then(parse) {
                let rank =
                    |v: &EntryView| order.iter().position(|id| *id == v.id).map_or(0, |i| i + 1);
                views.sort_by_key(rank);
            }
        }
    }
    Ok(())
}

fn parse(ids: &str) -> Option<Vec<i64>> {
    ids.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.parse().ok())
        .collect()
}
