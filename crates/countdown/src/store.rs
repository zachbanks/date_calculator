//! SQLite storage. Schema migrations ship in the binary and run when the
//! store opens. All times are stored as UTC text that sorts by time.

use crate::model::{
    Alert, AlertStatus, Channel, Entry, EntryState, Priority, Settings, Template, format_channels,
    parse_channels,
};
use chrono::{DateTime, NaiveDateTime, NaiveTime, Utc};
use datekit_core::alert::{AlertOffset, format_offsets, parse_offsets};
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::path::Path;

/// Each step moves the schema up one version (`PRAGMA user_version`).
const MIGRATIONS: &[&str] = &[r#"
CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE templates (
    id             INTEGER PRIMARY KEY,
    name           TEXT NOT NULL UNIQUE COLLATE NOCASE,
    offsets        TEXT NOT NULL,
    channels       TEXT,
    color          TEXT,
    priority       TEXT NOT NULL DEFAULT 'normal',
    repeats_yearly INTEGER NOT NULL DEFAULT 0,
    is_default     INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE entries (
    id             INTEGER PRIMARY KEY,
    title          TEXT NOT NULL,
    date_text      TEXT NOT NULL,
    target_local   TEXT NOT NULL,
    has_time       INTEGER NOT NULL,
    zone           TEXT,
    note           TEXT NOT NULL DEFAULT '',
    urls           TEXT NOT NULL DEFAULT '[]',
    template_id    INTEGER REFERENCES templates(id) ON DELETE SET NULL,
    color          TEXT,
    offsets        TEXT,
    channels       TEXT,
    priority       TEXT,
    repeats_yearly INTEGER,
    occurrence     INTEGER NOT NULL DEFAULT 0,
    state          TEXT NOT NULL DEFAULT 'active',
    created_at     TEXT NOT NULL,
    updated_at     TEXT NOT NULL,
    trashed_at     TEXT
);
CREATE TABLE alerts (
    id          INTEGER PRIMARY KEY,
    entry_id    INTEGER NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
    occurrence  INTEGER NOT NULL,
    offset_text TEXT NOT NULL,
    channel     TEXT NOT NULL,
    fire_at     TEXT NOT NULL,
    status      TEXT NOT NULL,
    attempts    INTEGER NOT NULL DEFAULT 0,
    next_try_at TEXT,
    late        INTEGER NOT NULL DEFAULT 0,
    last_error  TEXT,
    sent_at     TEXT
);
CREATE INDEX alerts_by_entry ON alerts(entry_id, occurrence);
CREATE INDEX alerts_by_status ON alerts(status);
INSERT INTO templates (name, offsets, color, priority, is_default) VALUES
    ('Default', '30d,7d,1d,0', NULL, 'normal', 1),
    ('Renewal', '90d,60d,30d,7d,0', '#d97706', 'normal', 0),
    ('Event', '7d,1d,2h,0', '#2563eb', 'high-day-of', 0);
"#];

/// A store error, already worded for the user where it matters.
#[derive(Debug)]
pub enum StoreError {
    Sql(rusqlite::Error),
    /// A stored value didn't parse; the database was edited by hand.
    Corrupt(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::Sql(e) => write!(f, "database error: {e}"),
            StoreError::Corrupt(m) => write!(f, "bad stored value: {m}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        StoreError::Sql(e)
    }
}

pub type StoreResult<T> = Result<T, StoreError>;

pub fn ts(t: DateTime<Utc>) -> String {
    t.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn parse_ts(s: &str) -> StoreResult<DateTime<Utc>> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%SZ")
        .map(|t| t.and_utc())
        .map_err(|_| StoreError::Corrupt(format!("timestamp {s}")))
}

fn opt_ts(s: Option<String>) -> StoreResult<Option<DateTime<Utc>>> {
    s.as_deref().map(parse_ts).transpose()
}

fn local_text(t: NaiveDateTime) -> String {
    t.format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn corrupt<T, E: std::fmt::Display>(r: Result<T, E>) -> StoreResult<T> {
    r.map_err(|e| StoreError::Corrupt(e.to_string()))
}

/// The database connection.
pub struct Store {
    conn: Connection,
}

impl Store {
    /// Opens (creating if needed) the database at `path` and migrates it.
    pub fn open(path: &Path) -> StoreResult<Store> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        Store::init(conn)
    }

    /// An in-memory database, for tests and previews.
    pub fn in_memory() -> StoreResult<Store> {
        Store::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> StoreResult<Store> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let version: usize = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version) {
            let tx = conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", i + 1)?;
            tx.commit()?;
        }
        Ok(Store { conn })
    }

    /// Writes a consistent copy of the database to `dest`.
    pub fn backup_to(&self, dest: &Path) -> StoreResult<()> {
        let mut out = Connection::open(dest)?;
        let backup = rusqlite::backup::Backup::new(&self.conn, &mut out)?;
        backup.run_to_completion(256, std::time::Duration::ZERO, None)?;
        Ok(())
    }

    // ----- settings -----

    pub fn settings(&self) -> StoreResult<Settings> {
        let mut settings = Settings::default();
        let mut stmt = self.conn.prepare("SELECT key, value FROM settings")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (key, value) = row?;
            match key.as_str() {
                "home_zone" => settings.home_zone = corrupt(value.parse())?,
                "alert_time" => {
                    settings.alert_time = corrupt(NaiveTime::parse_from_str(&value, "%H:%M"))?
                }
                "default_channels" => settings.default_channels = corrupt(parse_channels(&value))?,
                _ => {}
            }
        }
        Ok(settings)
    }

    pub fn save_settings(&self, s: &Settings) -> StoreResult<()> {
        let pairs = [
            ("home_zone", s.home_zone.name().to_string()),
            ("alert_time", s.alert_time.format("%H:%M").to_string()),
            ("default_channels", format_channels(&s.default_channels)),
        ];
        for (key, value) in pairs {
            self.conn.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )?;
        }
        Ok(())
    }

    // ----- templates -----

    const TEMPLATE_COLS: &str =
        "id, name, offsets, channels, color, priority, repeats_yearly, is_default";

    fn template_from_row(r: &Row) -> rusqlite::Result<RawTemplate> {
        Ok(RawTemplate {
            id: r.get(0)?,
            name: r.get(1)?,
            offsets: r.get(2)?,
            channels: r.get(3)?,
            color: r.get(4)?,
            priority: r.get(5)?,
            repeats_yearly: r.get(6)?,
            is_default: r.get(7)?,
        })
    }

    pub fn templates(&self) -> StoreResult<Vec<Template>> {
        let sql = format!(
            "SELECT {} FROM templates ORDER BY is_default DESC, name COLLATE NOCASE",
            Self::TEMPLATE_COLS
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let raw = stmt
            .query_map([], Self::template_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        raw.into_iter().map(RawTemplate::parse).collect()
    }

    pub fn template(&self, id: i64) -> StoreResult<Option<Template>> {
        let sql = format!(
            "SELECT {} FROM templates WHERE id = ?1",
            Self::TEMPLATE_COLS
        );
        self.conn
            .query_row(&sql, [id], Self::template_from_row)
            .optional()?
            .map(RawTemplate::parse)
            .transpose()
    }

    pub fn template_by_name(&self, name: &str) -> StoreResult<Option<Template>> {
        let sql = format!(
            "SELECT {} FROM templates WHERE name = ?1 COLLATE NOCASE",
            Self::TEMPLATE_COLS
        );
        self.conn
            .query_row(&sql, [name], Self::template_from_row)
            .optional()?
            .map(RawTemplate::parse)
            .transpose()
    }

    pub fn default_template(&self) -> StoreResult<Option<Template>> {
        let sql = format!(
            "SELECT {} FROM templates WHERE is_default = 1",
            Self::TEMPLATE_COLS
        );
        self.conn
            .query_row(&sql, [], Self::template_from_row)
            .optional()?
            .map(RawTemplate::parse)
            .transpose()
    }

    /// Inserts (id 0) or updates a template. Returns its id.
    pub fn save_template(&self, t: &Template) -> StoreResult<i64> {
        let channels = t.channels.as_deref().map(format_channels);
        let values = params![
            t.name,
            format_offsets(&t.offsets),
            channels,
            t.color,
            t.priority.as_str(),
            t.repeats_yearly,
        ];
        if t.id == 0 {
            self.conn.execute(
                "INSERT INTO templates (name, offsets, channels, color, priority, repeats_yearly)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                values,
            )?;
            Ok(self.conn.last_insert_rowid())
        } else {
            self.conn.execute(
                &format!(
                    "UPDATE templates SET name = ?1, offsets = ?2, channels = ?3, color = ?4,
                     priority = ?5, repeats_yearly = ?6 WHERE id = {}",
                    t.id
                ),
                values,
            )?;
            Ok(t.id)
        }
    }

    pub fn set_default_template(&mut self, id: i64) -> StoreResult<()> {
        let tx = self.conn.transaction()?;
        tx.execute("UPDATE templates SET is_default = (id = ?1)", [id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn delete_template(&self, id: i64) -> StoreResult<()> {
        self.conn
            .execute("DELETE FROM templates WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn entries_using_template(&self, id: i64) -> StoreResult<Vec<i64>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM entries WHERE template_id = ?1")?;
        let ids = stmt
            .query_map([id], |r| r.get(0))?
            .collect::<Result<Vec<i64>, _>>()?;
        Ok(ids)
    }

    // ----- entries -----

    const ENTRY_COLS: &str = "id, title, date_text, target_local, has_time, zone, note, urls,
        template_id, color, offsets, channels, priority, repeats_yearly, occurrence, state,
        created_at, updated_at, trashed_at";

    fn entry_from_row(r: &Row) -> rusqlite::Result<RawEntry> {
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
            repeats_yearly: r.get(13)?,
            occurrence: r.get(14)?,
            state: r.get(15)?,
            created_at: r.get(16)?,
            updated_at: r.get(17)?,
            trashed_at: r.get(18)?,
        })
    }

    pub fn entry(&self, id: i64) -> StoreResult<Option<Entry>> {
        let sql = format!("SELECT {} FROM entries WHERE id = ?1", Self::ENTRY_COLS);
        self.conn
            .query_row(&sql, [id], Self::entry_from_row)
            .optional()?
            .map(RawEntry::parse)
            .transpose()
    }

    pub fn entries(&self, state: EntryState) -> StoreResult<Vec<Entry>> {
        let sql = format!(
            "SELECT {} FROM entries WHERE state = ?1 ORDER BY id",
            Self::ENTRY_COLS
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let raw = stmt
            .query_map([state.as_str()], Self::entry_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        raw.into_iter().map(RawEntry::parse).collect()
    }

    /// Inserts (id 0) or updates an entry. Returns its id.
    pub fn save_entry(&self, e: &Entry) -> StoreResult<i64> {
        let urls = serde_json::to_string(&e.urls).expect("strings serialize");
        let values = params![
            e.title,
            e.date_text,
            local_text(e.target_local),
            e.has_time,
            e.zone,
            e.note,
            urls,
            e.template_id,
            e.color,
            e.offsets.as_deref().map(format_offsets),
            e.channels.as_deref().map(format_channels),
            e.priority.map(Priority::as_str),
            e.repeats_yearly,
            e.occurrence,
            e.state.as_str(),
            ts(e.created_at),
            ts(e.updated_at),
            e.trashed_at.map(ts),
        ];
        if e.id == 0 {
            self.conn.execute(
                "INSERT INTO entries (title, date_text, target_local, has_time, zone, note, urls,
                 template_id, color, offsets, channels, priority, repeats_yearly, occurrence,
                 state, created_at, updated_at, trashed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                 ?17, ?18)",
                values,
            )?;
            Ok(self.conn.last_insert_rowid())
        } else {
            self.conn.execute(
                &format!(
                    "UPDATE entries SET title = ?1, date_text = ?2, target_local = ?3,
                     has_time = ?4, zone = ?5, note = ?6, urls = ?7, template_id = ?8,
                     color = ?9, offsets = ?10, channels = ?11, priority = ?12,
                     repeats_yearly = ?13, occurrence = ?14, state = ?15, created_at = ?16,
                     updated_at = ?17, trashed_at = ?18 WHERE id = {}",
                    e.id
                ),
                values,
            )?;
            Ok(e.id)
        }
    }

    /// Deletes trashed entries (and their alerts) trashed before `cutoff`.
    pub fn purge_trash(&self, cutoff: DateTime<Utc>) -> StoreResult<usize> {
        Ok(self.conn.execute(
            "DELETE FROM entries WHERE state = 'trashed' AND trashed_at <= ?1",
            [ts(cutoff)],
        )?)
    }

    /// The earliest time a trashed entry becomes purgeable, given the
    /// retention period.
    pub fn oldest_trashed_at(&self) -> StoreResult<Option<DateTime<Utc>>> {
        let raw: Option<String> = self.conn.query_row(
            "SELECT MIN(trashed_at) FROM entries WHERE state = 'trashed'",
            [],
            |r| r.get(0),
        )?;
        opt_ts(raw)
    }

    // ----- alerts -----

    const ALERT_COLS: &str = "id, entry_id, occurrence, offset_text, channel, fire_at, status,
        attempts, next_try_at, late, last_error, sent_at";

    fn alert_from_row(r: &Row) -> rusqlite::Result<RawAlert> {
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

    fn alerts_where(&self, clause: &str, args: impl rusqlite::Params) -> StoreResult<Vec<Alert>> {
        let sql = format!("SELECT {} FROM alerts WHERE {clause}", Self::ALERT_COLS);
        let mut stmt = self.conn.prepare(&sql)?;
        let raw = stmt
            .query_map(args, Self::alert_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        raw.into_iter().map(RawAlert::parse).collect()
    }

    /// Every alert of an entry, all occurrences, by fire time.
    pub fn alerts_for(&self, entry_id: i64) -> StoreResult<Vec<Alert>> {
        self.alerts_where("entry_id = ?1 ORDER BY fire_at, channel", [entry_id])
    }

    /// Pending alerts of active entries due at or before `now`.
    pub fn due_alerts(&self, now: DateTime<Utc>) -> StoreResult<Vec<Alert>> {
        self.alerts_where(
            "status = 'pending' AND COALESCE(next_try_at, fire_at) <= ?1
             AND entry_id IN (SELECT id FROM entries WHERE state = 'active')
             ORDER BY fire_at, id",
            [ts(now)],
        )
    }

    /// When the next pending alert of an active entry is due.
    pub fn next_alert_due(&self) -> StoreResult<Option<DateTime<Utc>>> {
        let raw: Option<String> = self.conn.query_row(
            "SELECT MIN(COALESCE(next_try_at, fire_at)) FROM alerts WHERE status = 'pending'
             AND entry_id IN (SELECT id FROM entries WHERE state = 'active')",
            [],
            |r| r.get(0),
        )?;
        opt_ts(raw)
    }

    pub fn insert_alert(&self, a: &Alert) -> StoreResult<i64> {
        self.conn.execute(
            "INSERT INTO alerts (entry_id, occurrence, offset_text, channel, fire_at, status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                a.entry_id,
                a.occurrence,
                a.offset.to_string(),
                a.channel.as_str(),
                ts(a.fire_at),
                a.status.as_str(),
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn update_alert(&self, a: &Alert) -> StoreResult<()> {
        self.conn.execute(
            "UPDATE alerts SET status = ?1, attempts = ?2, next_try_at = ?3, late = ?4,
             last_error = ?5, sent_at = ?6 WHERE id = ?7",
            params![
                a.status.as_str(),
                a.attempts,
                a.next_try_at.map(ts),
                a.late,
                a.last_error,
                a.sent_at.map(ts),
                a.id,
            ],
        )?;
        Ok(())
    }

    pub fn delete_alert(&self, id: i64) -> StoreResult<()> {
        self.conn
            .execute("DELETE FROM alerts WHERE id = ?1", [id])?;
        Ok(())
    }
}

struct RawTemplate {
    id: i64,
    name: String,
    offsets: String,
    channels: Option<String>,
    color: Option<String>,
    priority: String,
    repeats_yearly: bool,
    is_default: bool,
}

impl RawTemplate {
    fn parse(self) -> StoreResult<Template> {
        Ok(Template {
            id: self.id,
            name: self.name,
            offsets: corrupt(parse_offsets(&self.offsets))?,
            channels: self
                .channels
                .as_deref()
                .map(parse_channels)
                .transpose()
                .map_err(StoreError::Corrupt)?,
            color: self.color,
            priority: corrupt(self.priority.parse())?,
            repeats_yearly: self.repeats_yearly,
            is_default: self.is_default,
        })
    }
}

struct RawEntry {
    id: i64,
    title: String,
    date_text: String,
    target_local: String,
    has_time: bool,
    zone: Option<String>,
    note: String,
    urls: String,
    template_id: Option<i64>,
    color: Option<String>,
    offsets: Option<String>,
    channels: Option<String>,
    priority: Option<String>,
    repeats_yearly: Option<bool>,
    occurrence: u32,
    state: String,
    created_at: String,
    updated_at: String,
    trashed_at: Option<String>,
}

impl RawEntry {
    fn parse(self) -> StoreResult<Entry> {
        Ok(Entry {
            id: self.id,
            title: self.title,
            date_text: self.date_text,
            target_local: corrupt(NaiveDateTime::parse_from_str(
                &self.target_local,
                "%Y-%m-%dT%H:%M:%S",
            ))?,
            has_time: self.has_time,
            zone: self.zone,
            note: self.note,
            urls: corrupt(serde_json::from_str(&self.urls))?,
            template_id: self.template_id,
            color: self.color,
            offsets: self
                .offsets
                .as_deref()
                .map(parse_offsets)
                .transpose()
                .map_err(|e| StoreError::Corrupt(e.to_string()))?,
            channels: self
                .channels
                .as_deref()
                .map(parse_channels)
                .transpose()
                .map_err(StoreError::Corrupt)?,
            priority: self
                .priority
                .as_deref()
                .map(str::parse::<Priority>)
                .transpose()
                .map_err(StoreError::Corrupt)?,
            repeats_yearly: self.repeats_yearly,
            occurrence: self.occurrence,
            state: corrupt(self.state.parse::<EntryState>())?,
            created_at: parse_ts(&self.created_at)?,
            updated_at: parse_ts(&self.updated_at)?,
            trashed_at: opt_ts(self.trashed_at)?,
        })
    }
}

struct RawAlert {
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
    fn parse(self) -> StoreResult<Alert> {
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
