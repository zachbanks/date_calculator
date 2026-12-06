//! Relative-day keywords (`today`, `yesterday`, `tomorrow`) and the
//! user-extensible alias table that maps words onto them.

use chrono::NaiveDate;
use std::collections::HashMap;

/// One of the three relative-day concepts that keyword aliases resolve to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelativeDay {
    Today,
    Yesterday,
    Tomorrow,
}

impl RelativeDay {
    /// Parses a canonical keyword name, as written on the right-hand side
    /// of an alias in a config file (e.g. `2moro = "tomorrow"`).
    /// Case-insensitive.
    pub fn from_canonical_name(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "today" => Some(Self::Today),
            "yesterday" => Some(Self::Yesterday),
            "tomorrow" => Some(Self::Tomorrow),
            _ => None,
        }
    }

    pub(super) fn resolve(self, reference: NaiveDate) -> NaiveDate {
        match self {
            Self::Today => reference,
            Self::Yesterday => reference - chrono::Duration::days(1),
            Self::Tomorrow => reference + chrono::Duration::days(1),
        }
    }
}

/// Maps alias words (e.g. `"today"`, `"td"`, `"tmrw"`) to the
/// [`RelativeDay`] they stand for.
///
/// Pre-populated with sensible built-in aliases via [`Default`]; extend it
/// with [`KeywordAliases::insert`] to add or override aliases (this is how
/// user config file entries are layered on top — see the `dcalc` crate's config module).
#[derive(Debug, Clone)]
pub struct KeywordAliases(HashMap<String, RelativeDay>);

impl Default for KeywordAliases {
    fn default() -> Self {
        let mut map = HashMap::new();
        for word in ["today", "now", "td"] {
            map.insert(word.to_string(), RelativeDay::Today);
        }
        for word in ["yesterday", "yest", "yd", "yday"] {
            map.insert(word.to_string(), RelativeDay::Yesterday);
        }
        for word in ["tomorrow", "tmrw", "tm", "tom", "tmr", "tmw"] {
            map.insert(word.to_string(), RelativeDay::Tomorrow);
        }
        Self(map)
    }
}

impl KeywordAliases {
    /// Adds a new alias, or repoints an existing one, to `keyword`.
    pub fn insert(&mut self, alias: impl Into<String>, keyword: RelativeDay) {
        self.0.insert(alias.into(), keyword);
    }

    pub(super) fn get(&self, word: &str) -> Option<RelativeDay> {
        self.0.get(word).copied()
    }
}
