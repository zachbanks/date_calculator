//! SQLite storage. Schema migrations ship in the binary and run when the
//! store opens. All times are stored as UTC text that sorts by time.

use crate::model::{
    Alert, Entry, EntryState, Priority, Settings, Template, format_channels, parse_channels,
};
use chrono::{DateTime, NaiveTime, Utc};
use datekit_core::alert::format_offsets;
pub use rows::ts;
use rows::{RawAlert, RawEntry, RawTemplate, corrupt, local_text, opt_ts, stored_repeat};
use rusqlite::{Connection, OptionalExtension, params};

mod groups;
mod notify;
mod rows;
use std::path::Path;

/// Each step moves the schema up one version (`PRAGMA user_version`).
const MIGRATIONS: &[&str] = &[
    r#"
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
"#,
    // The day-of alert ("0") became implied. Lists saved before then gain
    // it; an empty list still means no alerts. The app re-plans every
    // entry's alerts on its first tick.
    r#"
UPDATE entries SET offsets = offsets || ',0'
    WHERE offsets <> '' AND ',' || offsets || ',' NOT LIKE '%,0,%';
UPDATE templates SET offsets = offsets || ',0'
    WHERE offsets <> '' AND ',' || offsets || ',' NOT LIKE '%,0,%';
"#,
    // Repeats became a schedule ("2w", "1mo"; "" never; NULL on an entry
    // follows its template) instead of yes/no yearly. The current
    // occurrence is stored; NULL means "work it out from the yearly
    // occurrence count", which reading a row does.
    r#"
ALTER TABLE entries ADD COLUMN repeat TEXT;
UPDATE entries SET repeat = CASE repeats_yearly WHEN 1 THEN '1y' WHEN 0 THEN '' END;
ALTER TABLE entries DROP COLUMN repeats_yearly;
ALTER TABLE entries ADD COLUMN current_local TEXT;
ALTER TABLE templates ADD COLUMN repeat TEXT NOT NULL DEFAULT '';
UPDATE templates SET repeat = '1y' WHERE repeats_yearly = 1;
ALTER TABLE templates DROP COLUMN repeats_yearly;
"#,
    // Groups: a name entries are collected under on the board.
    "ALTER TABLE entries ADD COLUMN group_name TEXT;",
    // Home Assistant moved to a webhook: drop the old address, notify
    // service and access token, so no unused secret stays in the file.
    "DELETE FROM settings WHERE key IN ('notify.ha_url', 'notify.ha_service', 'notify.ha_token');",
];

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

/// The database connection.
pub struct Store {
    conn: Connection,
    /// Whether opening it migrated an existing database to a newer schema.
    upgraded: bool,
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
        let upgraded = version > 0 && version < MIGRATIONS.len();
        Ok(Store { conn, upgraded })
    }

    /// Whether opening it migrated an existing database (not a new one).
    pub fn upgraded(&self) -> bool {
        self.upgraded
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

    pub fn templates(&self) -> StoreResult<Vec<Template>> {
        let sql = format!(
            "SELECT {} FROM templates ORDER BY is_default DESC, name COLLATE NOCASE",
            RawTemplate::COLS
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let raw = stmt
            .query_map([], RawTemplate::from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        raw.into_iter().map(RawTemplate::parse).collect()
    }

    pub fn template(&self, id: i64) -> StoreResult<Option<Template>> {
        let sql = format!("SELECT {} FROM templates WHERE id = ?1", RawTemplate::COLS);
        self.conn
            .query_row(&sql, [id], RawTemplate::from_row)
            .optional()?
            .map(RawTemplate::parse)
            .transpose()
    }

    pub fn template_by_name(&self, name: &str) -> StoreResult<Option<Template>> {
        let sql = format!(
            "SELECT {} FROM templates WHERE name = ?1 COLLATE NOCASE",
            RawTemplate::COLS
        );
        self.conn
            .query_row(&sql, [name], RawTemplate::from_row)
            .optional()?
            .map(RawTemplate::parse)
            .transpose()
    }

    pub fn default_template(&self) -> StoreResult<Option<Template>> {
        let sql = format!(
            "SELECT {} FROM templates WHERE is_default = 1",
            RawTemplate::COLS
        );
        self.conn
            .query_row(&sql, [], RawTemplate::from_row)
            .optional()?
            .map(RawTemplate::parse)
            .transpose()
    }

    /// Inserts (id 0) or updates a template. Returns its id.
    pub fn save_template(&self, t: &Template) -> StoreResult<i64> {
        self.conn.execute(
            "INSERT INTO templates (id, name, offsets, channels, color, priority, repeat)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, offsets = excluded.offsets,
             channels = excluded.channels, color = excluded.color,
             priority = excluded.priority, repeat = excluded.repeat",
            params![
                (t.id != 0).then_some(t.id),
                t.name,
                format_offsets(&t.offsets),
                t.channels.as_deref().map(format_channels),
                t.color,
                t.priority.as_str(),
                stored_repeat(t.repeat),
            ],
        )?;
        Ok(self.saved_id(t.id))
    }

    /// The id of the row just saved by an upsert.
    fn saved_id(&self, id: i64) -> i64 {
        if id == 0 {
            self.conn.last_insert_rowid()
        } else {
            id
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

    // ----- entries -----

    pub fn entry(&self, id: i64) -> StoreResult<Option<Entry>> {
        let sql = format!("SELECT {} FROM entries WHERE id = ?1", RawEntry::COLS);
        self.conn
            .query_row(&sql, [id], RawEntry::from_row)
            .optional()?
            .map(RawEntry::parse)
            .transpose()
    }

    pub fn entries(&self, state: EntryState) -> StoreResult<Vec<Entry>> {
        let sql = format!(
            "SELECT {} FROM entries WHERE state = ?1 ORDER BY id",
            RawEntry::COLS
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let raw = stmt
            .query_map([state.as_str()], RawEntry::from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        raw.into_iter().map(RawEntry::parse).collect()
    }

    /// Every group name in use outside the trash, A to Z.
    pub fn group_names(&self) -> StoreResult<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT group_name FROM entries
             WHERE group_name IS NOT NULL AND state != 'trashed'
             ORDER BY group_name COLLATE NOCASE",
        )?;
        let names = stmt.query_map([], |r| r.get(0))?;
        Ok(names.collect::<rusqlite::Result<_>>()?)
    }

    /// Inserts (id 0) or updates an entry. Returns its id.
    pub fn save_entry(&self, e: &Entry) -> StoreResult<i64> {
        let urls = serde_json::to_string(&e.urls).expect("strings serialize");
        self.conn.execute(
            "INSERT INTO entries (id, title, date_text, target_local, current_local, has_time,
             zone, note, urls, template_id, color, offsets, channels, priority, repeat,
             occurrence, state, created_at, updated_at, trashed_at, group_name)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
             ?17, ?18, ?19, ?20, ?21)
             ON CONFLICT(id) DO UPDATE SET title = excluded.title,
             date_text = excluded.date_text, target_local = excluded.target_local,
             current_local = excluded.current_local,
             has_time = excluded.has_time, zone = excluded.zone, note = excluded.note,
             urls = excluded.urls, template_id = excluded.template_id,
             color = excluded.color, offsets = excluded.offsets,
             channels = excluded.channels, priority = excluded.priority,
             repeat = excluded.repeat, occurrence = excluded.occurrence,
             state = excluded.state, updated_at = excluded.updated_at,
             trashed_at = excluded.trashed_at, group_name = excluded.group_name",
            params![
                (e.id != 0).then_some(e.id),
                e.title,
                e.date_text,
                local_text(e.target_local),
                local_text(e.current_local),
                e.has_time,
                e.zone,
                e.note,
                urls,
                e.template_id,
                e.color,
                e.offsets.as_deref().map(format_offsets),
                e.channels.as_deref().map(format_channels),
                e.priority.map(Priority::as_str),
                e.repeat.map(stored_repeat),
                e.occurrence,
                e.state.as_str(),
                ts(e.created_at),
                ts(e.updated_at),
                e.trashed_at.map(ts),
                e.group,
            ],
        )?;
        Ok(self.saved_id(e.id))
    }

    /// Deletes trashed entries (and their alerts) trashed before `cutoff`.
    pub fn purge_trash(&self, cutoff: DateTime<Utc>) -> StoreResult<usize> {
        Ok(self.conn.execute(
            "DELETE FROM entries WHERE state = 'trashed' AND trashed_at <= ?1",
            [ts(cutoff)],
        )?)
    }

    /// Deletes one trashed entry and its alerts; false if it isn't in
    /// the trash.
    pub fn delete_trashed(&self, id: i64) -> StoreResult<bool> {
        let sql = "DELETE FROM entries WHERE id = ?1 AND state = 'trashed'";
        Ok(self.conn.execute(sql, [id])? == 1)
    }

    /// Deletes every trashed entry and its alerts; returns how many.
    pub fn empty_trash(&self) -> StoreResult<usize> {
        Ok(self
            .conn
            .execute("DELETE FROM entries WHERE state = 'trashed'", [])?)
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

    fn alerts_where(&self, clause: &str, args: impl rusqlite::Params) -> StoreResult<Vec<Alert>> {
        let sql = format!("SELECT {} FROM alerts WHERE {clause}", RawAlert::COLS);
        let mut stmt = self.conn.prepare(&sql)?;
        let raw = stmt
            .query_map(args, RawAlert::from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        raw.into_iter().map(RawAlert::parse).collect()
    }

    /// Every alert of an entry, all occurrences, by fire time.
    pub fn alerts_for(&self, entry_id: i64) -> StoreResult<Vec<Alert>> {
        self.alerts_where("entry_id = ?1 ORDER BY fire_at, channel", [entry_id])
    }

    /// Pending alerts due at or before `now`. Done entries are included so
    /// a retry in flight when the entry finished still completes.
    pub fn due_alerts(&self, now: DateTime<Utc>) -> StoreResult<Vec<Alert>> {
        self.alerts_where(
            "status = 'pending' AND COALESCE(next_try_at, fire_at) <= ?1
             AND entry_id IN (SELECT id FROM entries WHERE state IN ('active', 'done'))
             ORDER BY fire_at, id",
            [ts(now)],
        )
    }

    /// When the next pending alert (see [`Store::due_alerts`]) is due.
    pub fn next_alert_due(&self) -> StoreResult<Option<DateTime<Utc>>> {
        let raw: Option<String> = self.conn.query_row(
            "SELECT MIN(COALESCE(next_try_at, fire_at)) FROM alerts WHERE status = 'pending'
             AND entry_id IN (SELECT id FROM entries WHERE state IN ('active', 'done'))",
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
