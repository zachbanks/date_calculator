//! Row types: how each table's columns map to model values, and the
//! text formats times are stored in.

use super::{StoreError, StoreResult};
use crate::model::{
    Alert, AlertStatus, Channel, Entry, EntryState, Priority, Template, parse_channels,
};
use chrono::{DateTime, NaiveDateTime, Utc};
use datekit_core::alert::{AlertOffset, AlertOffsetError, parse_offsets};
use datekit_core::repeat::Repeat;
use rusqlite::Row;

const UTC_FORMAT: &str = "%Y-%m-%dT%H:%M:%SZ";
const LOCAL_FORMAT: &str = "%Y-%m-%dT%H:%M:%S";

/// A UTC time as stored: text that sorts by time.
pub fn ts(t: DateTime<Utc>) -> String {
    t.format(UTC_FORMAT).to_string()
}

pub fn parse_ts(s: &str) -> StoreResult<DateTime<Utc>> {
    NaiveDateTime::parse_from_str(s, UTC_FORMAT)
        .map(|t| t.and_utc())
        .map_err(|_| StoreError::Corrupt(format!("timestamp {s}")))
}

pub fn opt_ts(s: Option<String>) -> StoreResult<Option<DateTime<Utc>>> {
    s.as_deref().map(parse_ts).transpose()
}

/// A wall-clock time as stored.
pub fn local_text(t: NaiveDateTime) -> String {
    t.format(LOCAL_FORMAT).to_string()
}

/// Stored offsets; an empty list (no alerts at all) is stored as "".
fn stored_offsets(text: &str) -> Result<Vec<AlertOffset>, AlertOffsetError> {
    if text.is_empty() {
        return Ok(Vec::new());
    }
    parse_offsets(text)
}

/// A repeat as stored: "" never repeats.
pub fn stored_repeat(repeat: Option<Repeat>) -> String {
    repeat.map(|r| r.to_string()).unwrap_or_default()
}

fn parse_repeat(text: &str) -> StoreResult<Option<Repeat>> {
    corrupt(
        (!text.is_empty())
            .then(|| text.parse::<Repeat>())
            .transpose(),
    )
}

fn parse_local(text: &str) -> StoreResult<NaiveDateTime> {
    corrupt(NaiveDateTime::parse_from_str(text, LOCAL_FORMAT))
}

pub fn corrupt<T, E: std::fmt::Display>(r: Result<T, E>) -> StoreResult<T> {
    r.map_err(|e| StoreError::Corrupt(e.to_string()))
}

pub struct RawTemplate {
    id: i64,
    name: String,
    offsets: String,
    channels: Option<String>,
    color: Option<String>,
    priority: String,
    repeat: String,
    is_default: bool,
}

impl RawTemplate {
    pub const COLS: &str = "id, name, offsets, channels, color, priority, repeat, is_default";

    pub fn from_row(r: &Row) -> rusqlite::Result<RawTemplate> {
        Ok(RawTemplate {
            id: r.get(0)?,
            name: r.get(1)?,
            offsets: r.get(2)?,
            channels: r.get(3)?,
            color: r.get(4)?,
            priority: r.get(5)?,
            repeat: r.get(6)?,
            is_default: r.get(7)?,
        })
    }

    pub fn parse(self) -> StoreResult<Template> {
        Ok(Template {
            id: self.id,
            name: self.name,
            offsets: corrupt(stored_offsets(&self.offsets))?,
            channels: corrupt(self.channels.as_deref().map(parse_channels).transpose())?,
            color: self.color,
            priority: corrupt(self.priority.parse())?,
            repeat: parse_repeat(&self.repeat)?,
            is_default: self.is_default,
        })
    }
}

pub struct RawEntry {
    id: i64,
    title: String,
    date_text: String,
    target_local: String,
    current_local: Option<String>,
    has_time: bool,
    zone: Option<String>,
    note: String,
    urls: String,
    template_id: Option<i64>,
    color: Option<String>,
    offsets: Option<String>,
    channels: Option<String>,
    priority: Option<String>,
    repeat: Option<String>,
    occurrence: u32,
    state: String,
    created_at: String,
    updated_at: String,
    trashed_at: Option<String>,
    group: Option<String>,
}

impl RawEntry {
    pub const COLS: &str = "id, title, date_text, target_local, has_time, zone, note, urls,
        template_id, color, offsets, channels, priority, repeat, occurrence, state,
        created_at, updated_at, trashed_at, current_local, group_name";

    pub fn from_row(r: &Row) -> rusqlite::Result<RawEntry> {
        Ok(RawEntry {
            id: r.get(0)?,
            title: r.get(1)?,
            date_text: r.get(2)?,
            target_local: r.get(3)?,
            has_time: r.get(4)?,
            zone: r.get(5)?,
            note: r.get(6)?,
            urls: r.get(7)?,
            template_id: r.get(8)?,
            color: r.get(9)?,
            offsets: r.get(10)?,
            channels: r.get(11)?,
            priority: r.get(12)?,
            repeat: r.get(13)?,
            occurrence: r.get(14)?,
            state: r.get(15)?,
            created_at: r.get(16)?,
            updated_at: r.get(17)?,
            trashed_at: r.get(18)?,
            current_local: r.get(19)?,
            group: r.get(20)?,
        })
    }

    pub fn parse(self) -> StoreResult<Entry> {
        let target_local = parse_local(&self.target_local)?;
        // Rows from before custom repeats count yearly occurrences.
        let current_local = match &self.current_local {
            Some(text) => parse_local(text)?,
            None => Repeat::YEARLY
                .nth(target_local, self.occurrence)
                .unwrap_or(target_local),
        };
        Ok(Entry {
            id: self.id,
            title: self.title,
            date_text: self.date_text,
            target_local,
            current_local,
            has_time: self.has_time,
            zone: self.zone,
            note: self.note,
            urls: corrupt(serde_json::from_str(&self.urls))?,
            template_id: self.template_id,
            color: self.color,
            offsets: corrupt(self.offsets.as_deref().map(stored_offsets).transpose())?,
            channels: corrupt(self.channels.as_deref().map(parse_channels).transpose())?,
            priority: corrupt(
                self.priority
                    .as_deref()
                    .map(str::parse::<Priority>)
                    .transpose(),
            )?,
            repeat: self.repeat.as_deref().map(parse_repeat).transpose()?,
            group: self.group,
            occurrence: self.occurrence,
            state: corrupt(self.state.parse::<EntryState>())?,
            created_at: parse_ts(&self.created_at)?,
            updated_at: parse_ts(&self.updated_at)?,
            trashed_at: opt_ts(self.trashed_at)?,
        })
    }
}

pub struct RawAlert {
    id: i64,
    entry_id: i64,
    occurrence: u32,
    offset: String,
    channel: String,
    fire_at: String,
    status: String,
    attempts: u32,
    next_try_at: Option<String>,
    late: bool,
    last_error: Option<String>,
    sent_at: Option<String>,
}

impl RawAlert {
    pub const COLS: &str = "id, entry_id, occurrence, offset_text, channel, fire_at, status,
        attempts, next_try_at, late, last_error, sent_at";

    pub fn from_row(r: &Row) -> rusqlite::Result<RawAlert> {
        Ok(RawAlert {
            id: r.get(0)?,
            entry_id: r.get(1)?,
            occurrence: r.get(2)?,
            offset: r.get(3)?,
            channel: r.get(4)?,
            fire_at: r.get(5)?,
            status: r.get(6)?,
            attempts: r.get(7)?,
            next_try_at: r.get(8)?,
            late: r.get(9)?,
            last_error: r.get(10)?,
            sent_at: r.get(11)?,
        })
    }

    pub fn parse(self) -> StoreResult<Alert> {
        Ok(Alert {
            id: self.id,
            entry_id: self.entry_id,
            occurrence: self.occurrence,
            offset: corrupt(self.offset.parse::<AlertOffset>())?,
            channel: corrupt(self.channel.parse::<Channel>())?,
            fire_at: parse_ts(&self.fire_at)?,
            status: corrupt(self.status.parse::<AlertStatus>())?,
            attempts: self.attempts,
            next_try_at: opt_ts(self.next_try_at)?,
            late: self.late,
            last_error: self.last_error,
            sent_at: opt_ts(self.sent_at)?,
        })
    }
}
