//! The countdown application: every operation the API and web pages
//! perform, plus the scheduler tick. Time comes only from the injected
//! clock.

use crate::clock::Clock;
use crate::model::{
    Channel, Effective, Entry, EntryState, Priority, Settings, Template, parse_channels,
    validate_color, validate_template_name, validate_url,
};
use crate::schedule::{
    self, Due, TRASH_KEEP, advance_occurrence, classify, initial_status, plan, record_outcome,
    sync_alerts,
};
use crate::sender::{SendOutcome, Senders};
use crate::store::{Store, StoreError};
use crate::view::{AlertView, Countdown, EntryView, TargetView, countdown, occurrence_end};
use chrono::{DateTime, NaiveDateTime, NaiveTime, Utc};
use chrono_tz::Tz;
use datekit_core::alert::parse_offsets;
use datekit_core::calc::{CalcOutput, CalcRequest, ClockStyle, calculate};
use datekit_core::date_expr::{ParseContext, ParsedExpr, parse_expr};
use datekit_core::duration::OutputFormat;
use datekit_core::quick_add::{QuickAddError, parse_quick_add};
use datekit_core::zone::ZoneTable;
use serde::{Deserialize, Deserializer, Serialize};
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::Notify;

/// A failed operation: a stable machine-readable code and a message
/// for people.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AppError {
    pub code: &'static str,
    pub message: String,
}

impl AppError {
    pub fn new(code: &'static str, message: impl Into<String>) -> AppError {
        AppError {
            code,
            message: message.into(),
        }
    }

    pub fn not_found(what: &str) -> AppError {
        AppError::new("not_found", format!("{what} not found"))
    }

    fn invalid(message: impl Into<String>) -> AppError {
        AppError::new("invalid_input", message)
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl From<StoreError> for AppError {
    fn from(e: StoreError) -> Self {
        tracing::error!("{e}");
        AppError::new("internal", "internal error; see the server log")
    }
}

impl From<QuickAddError> for AppError {
    fn from(e: QuickAddError) -> Self {
        let code = match e {
            QuickAddError::NoTitle => "missing_title",
            QuickAddError::NoDate(_) | QuickAddError::BadDate { .. } => "invalid_date",
            QuickAddError::BadOffsets(_) => "invalid_offsets",
            QuickAddError::BadTemplate => "invalid_template",
        };
        AppError::new(code, e.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;

/// `Some(None)` for an explicit JSON `null` (clear the override), `None`
/// when the field is absent (leave it).
fn nullable<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

/// Fields to create or change an entry. Absent fields are left alone;
/// `null` on an override clears it back to the template's value.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntryInput {
    /// A quick-add line (create only): title, date, `@offsets`,
    /// `#template`. Other fields are applied on top.
    pub line: Option<String>,
    pub title: Option<String>,
    /// A date expression in dcalc syntax.
    pub date: Option<String>,
    pub note: Option<String>,
    pub urls: Option<Vec<String>>,
    #[serde(default, deserialize_with = "nullable")]
    pub template: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    pub color: Option<Option<String>>,
    /// e.g. "30d,7d,1d,0".
    #[serde(default, deserialize_with = "nullable")]
    pub offsets: Option<Option<String>>,
    /// e.g. "ha,pushover"; "" sends nothing.
    #[serde(default, deserialize_with = "nullable")]
    pub channels: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    pub priority: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    pub repeats_yearly: Option<Option<bool>>,
}

/// Fields to create or change a template.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateInput {
    pub name: Option<String>,
    pub offsets: Option<String>,
    /// `null` uses the default channels.
    #[serde(default, deserialize_with = "nullable")]
    pub channels: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    pub color: Option<Option<String>>,
    pub priority: Option<String>,
    pub repeats_yearly: Option<bool>,
}

/// Fields to change in the settings.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsInput {
    /// IANA name, e.g. "America/New_York".
    pub home_zone: Option<String>,
    /// "09:00".
    pub alert_time: Option<String>,
    pub default_channels: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SettingsView {
    pub home_zone: String,
    pub alert_time: String,
    pub default_channels: Vec<Channel>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TemplateView {
    pub id: i64,
    pub name: String,
    pub offsets: Vec<String>,
    /// `None` uses the default channels.
    pub channels: Option<Vec<Channel>>,
    pub color: Option<String>,
    pub priority: &'static str,
    pub repeats_yearly: bool,
    pub is_default: bool,
}

impl From<&Template> for TemplateView {
    fn from(t: &Template) -> Self {
        TemplateView {
            id: t.id,
            name: t.name.clone(),
            offsets: t.offsets.iter().map(ToString::to_string).collect(),
            channels: t.channels.clone(),
            color: t.color.clone(),
            priority: t.priority.as_str(),
            repeats_yearly: t.repeats_yearly,
            is_default: t.is_default,
        }
    }
}

/// What to preview: a quick-add line, or a calculation.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParseInput {
    /// A quick-add line.
    pub line: Option<String>,
    /// Calculator: words as typed to dcalc, e.g. "yd +10w in UTC".
    pub expr: Option<String>,
    /// Calculator: start expression (default today).
    pub start: Option<String>,
    /// Calculator: end expression.
    pub end: Option<String>,
    /// Calculator: convert to this zone.
    #[serde(rename = "in")]
    pub in_zone: Option<String>,
    /// Calculator: "12h" for a 12-hour clock.
    pub clock: Option<String>,
}

/// A quick-add line as it would be saved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct QuickAddPreview {
    pub title: String,
    pub date_text: String,
    pub target: TargetView,
    pub countdown: Countdown,
    pub template: Option<String>,
    pub offsets: Vec<String>,
    pub channels: Vec<Channel>,
    pub alerts: Vec<AlertView>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ParseResult {
    Entry(Box<QuickAddPreview>),
    Calc { lines: Vec<String> },
}

/// Server configuration that isn't stored in the database.
#[derive(Clone, Debug)]
pub struct AppConfig {
    /// Bearer token for /api/v1.
    pub api_token: String,
    /// Base URL of the web app, used in push links (no trailing slash).
    pub public_url: String,
}

pub struct App {
    store: Mutex<Store>,
    clock: Arc<dyn Clock>,
    senders: Senders,
    pub config: AppConfig,
    wake: Notify,
    tick_lock: tokio::sync::Mutex<()>,
}

impl App {
    pub fn new(store: Store, clock: Arc<dyn Clock>, senders: Senders, config: AppConfig) -> App {
        App {
            store: Mutex::new(store),
            clock,
            senders,
            config,
            wake: Notify::new(),
            tick_lock: tokio::sync::Mutex::new(()),
        }
    }

    pub fn now(&self) -> DateTime<Utc> {
        self.clock.now()
    }

    fn db(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Resolves when an edit may have changed the next wake time.
    pub async fn changed(&self) {
        self.wake.notified().await;
    }

    fn poke(&self) {
        self.wake.notify_one();
    }

    /// The configured channels.
    pub fn channels_configured(&self) -> Vec<Channel> {
        Channel::ALL
            .into_iter()
            .filter(|c| self.senders.contains_key(c))
            .collect()
    }

    // ----- settings -----

    pub fn settings(&self) -> AppResult<Settings> {
        Ok(self.db().settings()?)
    }

    pub fn settings_view(&self) -> AppResult<SettingsView> {
        let s = self.settings()?;
        Ok(SettingsView {
            home_zone: s.home_zone.name().to_string(),
            alert_time: s.alert_time.format("%H:%M").to_string(),
            default_channels: s.default_channels,
        })
    }

    pub fn update_settings(&self, input: SettingsInput) -> AppResult<SettingsView> {
        let mut s = self.settings()?;
        if let Some(zone) = input.home_zone {
            s.home_zone = ZoneTable::parse_iana(zone.trim()).ok_or_else(|| {
                AppError::new(
                    "invalid_zone",
                    format!(
                        "unknown time zone \"{zone}\" (use an IANA name like America/New_York)"
                    ),
                )
            })?;
        }
        if let Some(time) = input.alert_time {
            s.alert_time = NaiveTime::parse_from_str(time.trim(), "%H:%M").map_err(|_| {
                AppError::invalid(format!("invalid alert time \"{time}\" (use HH:MM)"))
            })?;
        }
        if let Some(channels) = input.default_channels {
            s.default_channels =
                parse_channels(&channels).map_err(|m| AppError::new("invalid_channel", m))?;
        }
        let now = self.now();
        {
            let db = self.db();
            db.save_settings(&s)?;
            for state in [EntryState::Active] {
                for mut entry in db.entries(state)? {
                    let eff = effective(&db, &entry, &s)?;
                    if advance_if_yearly(&mut entry, &eff, &s, now) {
                        db.save_entry(&entry)?;
                    }
                    sync_alerts(&db, &entry, &eff, &s, now)?;
                }
            }
        }
        self.poke();
        self.settings_view()
    }

    // ----- templates -----

    pub fn templates(&self) -> AppResult<Vec<TemplateView>> {
        Ok(self
            .db()
            .templates()?
            .iter()
            .map(TemplateView::from)
            .collect())
    }

    pub fn template(&self, id: i64) -> AppResult<TemplateView> {
        let t = self
            .db()
            .template(id)?
            .ok_or_else(|| AppError::not_found("template"))?;
        Ok(TemplateView::from(&t))
    }

    pub fn create_template(&self, input: TemplateInput) -> AppResult<TemplateView> {
        let mut t = Template {
            id: 0,
            name: String::new(),
            offsets: Vec::new(),
            channels: None,
            color: None,
            priority: Priority::Normal,
            repeats_yearly: false,
            is_default: false,
        };
        if input.name.is_none() || input.offsets.is_none() {
            return Err(AppError::invalid("a template needs a name and offsets"));
        }
        apply_template_input(&mut t, input)?;
        let id = {
            let db = self.db();
            ensure_unique_name(&db, &t.name, None)?;
            db.save_template(&t)?
        };
        self.template(id)
    }

    pub fn update_template(&self, id: i64, input: TemplateInput) -> AppResult<TemplateView> {
        let now = self.now();
        {
            let db = self.db();
            let mut t = db
                .template(id)?
                .ok_or_else(|| AppError::not_found("template"))?;
            apply_template_input(&mut t, input)?;
            ensure_unique_name(&db, &t.name, Some(id))?;
            db.save_template(&t)?;
            resync_entries(&db, &db.entries_using_template(id)?, now)?;
        }
        self.poke();
        self.template(id)
    }

    pub fn set_default_template(&self, id: i64) -> AppResult<TemplateView> {
        {
            let mut db = self.db();
            db.template(id)?
                .ok_or_else(|| AppError::not_found("template"))?;
            db.set_default_template(id)?;
        }
        self.template(id)
    }

    /// Deletes a template. Its entries keep working with their own
    /// overrides and fall back to the built-in alerts.
    pub fn delete_template(&self, id: i64) -> AppResult<()> {
        let now = self.now();
        {
            let db = self.db();
            let t = db
                .template(id)?
                .ok_or_else(|| AppError::not_found("template"))?;
            if t.is_default {
                return Err(AppError::new(
                    "conflict",
                    "this is the default template; make another one the default first",
                ));
            }
            let users = db.entries_using_template(id)?;
            db.delete_template(id)?;
            resync_entries(&db, &users, now)?;
        }
        self.poke();
        Ok(())
    }

    // ----- entries -----

    fn reference(&self, settings: &Settings) -> NaiveDateTime {
        self.now().with_timezone(&settings.home_zone).naive_local()
    }

    pub fn entry(&self, id: i64) -> AppResult<EntryView> {
        let db = self.db();
        let entry = db.entry(id)?.ok_or_else(|| AppError::not_found("entry"))?;
        let settings = db.settings()?;
        self.view(&db, &entry, &settings)
    }

    fn view(&self, db: &Store, entry: &Entry, settings: &Settings) -> AppResult<EntryView> {
        let eff = effective(db, entry, settings)?;
        let alerts = db.alerts_for(entry.id)?;
        Ok(EntryView::new(
            entry,
            &eff,
            &alerts,
            settings,
            &self.config.public_url,
            self.now(),
        ))
    }

    /// Entries in `state`. Active ones are soonest first; the rest most
    /// recent first.
    pub fn entries(&self, state: EntryState) -> AppResult<Vec<EntryView>> {
        let db = self.db();
        let settings = db.settings()?;
        let mut views = db
            .entries(state)?
            .iter()
            .map(|e| self.view(&db, e, &settings))
            .collect::<AppResult<Vec<_>>>()?;
        views.sort_by_key(|v| v.target.instant);
        match state {
            EntryState::Active => {}
            EntryState::Trashed => views.sort_by_key(|v| std::cmp::Reverse(v.trashed_at)),
            _ => views.reverse(),
        }
        Ok(views)
    }

    pub fn create_entry(&self, input: EntryInput) -> AppResult<EntryView> {
        let now = self.now();
        let id = {
            let db = self.db();
            let settings = db.settings()?;
            let reference = self.reference(&settings);
            let (mut entry, mut input) = new_entry_from(&db, input, reference, now)?;
            input.line = None;
            apply_entry_input(&db, &mut entry, input, reference)?;
            check_target(&entry, &settings)?;
            let eff = effective(&db, &entry, &settings)?;
            advance_if_yearly(&mut entry, &eff, &settings, now);
            entry.id = db.save_entry(&entry)?;
            sync_alerts(&db, &entry, &eff, &settings, now)?;
            entry.id
        };
        self.poke();
        self.entry(id)
    }

    pub fn update_entry(&self, id: i64, input: EntryInput) -> AppResult<EntryView> {
        if input.line.is_some() {
            return Err(AppError::invalid("\"line\" is only for creating entries"));
        }
        let now = self.now();
        {
            let db = self.db();
            let settings = db.settings()?;
            let mut entry = db.entry(id)?.ok_or_else(|| AppError::not_found("entry"))?;
            let date_changed = input.date.is_some();
            apply_entry_input(&db, &mut entry, input, self.reference(&settings))?;
            check_target(&entry, &settings)?;
            let eff = effective(&db, &entry, &settings)?;
            if date_changed {
                entry.occurrence = 0;
                // A finished entry given a future date counts down again.
                if entry.state == EntryState::Done
                    && occurrence_end(&entry.target(), settings.home_zone) > now
                {
                    entry.state = EntryState::Active;
                }
            }
            advance_if_yearly(&mut entry, &eff, &settings, now);
            entry.updated_at = now;
            db.save_entry(&entry)?;
            sync_alerts(&db, &entry, &eff, &settings, now)?;
        }
        self.poke();
        self.entry(id)
    }

    fn set_state(&self, id: i64, state: EntryState) -> AppResult<EntryView> {
        let now = self.now();
        {
            let db = self.db();
            let settings = db.settings()?;
            let mut entry = db.entry(id)?.ok_or_else(|| AppError::not_found("entry"))?;
            entry.state = state;
            entry.trashed_at = (state == EntryState::Trashed).then_some(now);
            entry.updated_at = now;
            let eff = effective(&db, &entry, &settings)?;
            if state == EntryState::Active {
                advance_if_yearly(&mut entry, &eff, &settings, now);
                if occurrence_end(&entry.target(), settings.home_zone) <= now {
                    entry.state = EntryState::Done;
                }
            }
            db.save_entry(&entry)?;
            sync_alerts(&db, &entry, &eff, &settings, now)?;
        }
        self.poke();
        self.entry(id)
    }

    /// Moves an entry to Trash; it is purged 30 days later.
    pub fn trash_entry(&self, id: i64) -> AppResult<EntryView> {
        self.set_state(id, EntryState::Trashed)
    }

    pub fn archive_entry(&self, id: i64) -> AppResult<EntryView> {
        self.set_state(id, EntryState::Archived)
    }

    /// Back from Trash or Archive: active again, or Done if its date has
    /// passed.
    pub fn restore_entry(&self, id: i64) -> AppResult<EntryView> {
        self.set_state(id, EntryState::Active)
    }

    // ----- preview and calculator -----

    pub fn parse(&self, input: ParseInput) -> AppResult<ParseResult> {
        if let Some(line) = &input.line {
            return self
                .preview_line(line)
                .map(|p| ParseResult::Entry(Box::new(p)));
        }
        let settings = self.settings()?;
        let mut tokens: Vec<String> = Vec::new();
        if let Some(expr) = &input.expr {
            tokens.extend(expr.split_whitespace().map(String::from));
        } else {
            tokens.extend(input.start.iter().filter(|s| !s.trim().is_empty()).cloned());
            match &input.end {
                Some(end) if !end.trim().is_empty() => tokens.push(end.clone()),
                _ => return Err(AppError::new("invalid_date", "enter an end date")),
            }
            if let Some(zone) = input.in_zone.as_ref().filter(|z| !z.trim().is_empty()) {
                tokens.push("in".into());
                tokens.push(zone.trim().into());
            }
        }
        if tokens.is_empty() {
            return Err(AppError::new("invalid_date", "enter a date expression"));
        }
        let clock = match input.clock.as_deref() {
            Some("12h") => ClockStyle::Hour12,
            _ => ClockStyle::Hour24,
        };
        let output: CalcOutput = calculate(&CalcRequest {
            tokens: &tokens,
            reference: self.reference(&settings),
            ctx: &ParseContext::default(),
            home: settings.home_zone,
            clock,
            format: OutputFormat::Long,
        })
        .map_err(|m| AppError::new("invalid_date", m))?;
        Ok(ParseResult::Calc {
            lines: output.lines(),
        })
    }

    /// How a quick-add line would be saved, without saving it.
    pub fn preview_line(&self, line: &str) -> AppResult<QuickAddPreview> {
        let now = self.now();
        let db = self.db();
        let settings = db.settings()?;
        let reference = self.reference(&settings);
        let (mut entry, _) = new_entry_from(
            &db,
            EntryInput {
                line: Some(line.to_string()),
                ..EntryInput::default()
            },
            reference,
            now,
        )?;
        check_target(&entry, &settings)?;
        let eff = effective(&db, &entry, &settings)?;
        advance_if_yearly(&mut entry, &eff, &settings, now);
        let target = entry.target();
        let alerts = plan(&entry, &eff, &settings)
            .into_iter()
            .map(|p| {
                let alert = crate::model::Alert {
                    id: 0,
                    entry_id: 0,
                    occurrence: entry.occurrence,
                    offset: p.offset,
                    channel: p.channel,
                    fire_at: p.fire_at,
                    status: initial_status(p.fire_at, now),
                    attempts: 0,
                    next_try_at: None,
                    late: false,
                    last_error: None,
                    sent_at: None,
                };
                AlertView::new(&alert, entry.has_time, settings.home_zone)
            })
            .collect();
        Ok(QuickAddPreview {
            title: entry.title.clone(),
            date_text: entry.date_text.clone(),
            target: TargetView::new(&target, settings.home_zone),
            countdown: countdown(&target, settings.home_zone, now),
            template: eff.template_name.clone(),
            offsets: eff.offsets.iter().map(ToString::to_string).collect(),
            channels: eff.channels.clone(),
            alerts,
        })
    }

    // ----- scheduler -----

    /// Does everything that is due at the clock's current time: purge
    /// old trash, send (or mark missed) due alerts, and roll finished
    /// occurrences. Returns when there is next work to do.
    pub async fn tick(&self) -> AppResult<Option<DateTime<Utc>>> {
        let _one_at_a_time = self.tick_lock.lock().await;
        let now = self.now();

        let due = {
            let db = self.db();
            db.purge_trash(now - TRASH_KEEP)?;
            db.due_alerts(now)?
        };

        for mut alert in due {
            let (entry, eff, settings) = {
                let db = self.db();
                let Some(entry) = db.entry(alert.entry_id)? else {
                    continue;
                };
                let settings = db.settings()?;
                let eff = effective(&db, &entry, &settings)?;
                (entry, eff, settings)
            };
            match classify(&alert, now) {
                Due::Missed => alert.status = crate::model::AlertStatus::Missed,
                Due::Send { late } => {
                    alert.late = late;
                    let message =
                        schedule::message(&entry, &eff, &alert, &settings, &self.config.public_url);
                    let outcome = match self.senders.get(&alert.channel) {
                        Some(sender) => sender.send(&message).await,
                        None => SendOutcome::Permanent(format!(
                            "{} is not configured on the server",
                            alert.channel.display_name()
                        )),
                    };
                    if let SendOutcome::Retryable(e) | SendOutcome::Permanent(e) = &outcome {
                        tracing::warn!(entry = entry.id, channel = %alert.channel, "send failed: {e}");
                    }
                    record_outcome(&mut alert, outcome, now);
                }
            }
            self.db().update_alert(&alert)?;
        }

        let db = self.db();
        let settings = db.settings()?;
        schedule::roll_finished(&db, &settings, now, |e| effective(&db, e, &settings))?;
        Ok(schedule::next_wake(&db, &settings)?)
    }
}

/// An entry's effective settings, looking up its template (or the
/// default template when it has none).
fn effective(db: &Store, entry: &Entry, settings: &Settings) -> Result<Effective, StoreError> {
    let template = match entry.template_id {
        Some(id) => db.template(id)?,
        None => None,
    };
    Ok(Effective::resolve(entry, template.as_ref(), settings))
}

fn advance_if_yearly(
    entry: &mut Entry,
    eff: &Effective,
    settings: &Settings,
    now: DateTime<Utc>,
) -> bool {
    eff.repeats_yearly && advance_occurrence(entry, settings, now)
}

/// Re-syncs the alerts of the given entries after a template change.
fn resync_entries(db: &Store, ids: &[i64], now: DateTime<Utc>) -> Result<(), StoreError> {
    let settings = db.settings()?;
    for &id in ids {
        if let Some(mut entry) = db.entry(id)?
            && entry.state == EntryState::Active
        {
            let eff = effective(db, &entry, &settings)?;
            if advance_if_yearly(&mut entry, &eff, &settings, now) {
                db.save_entry(&entry)?;
            }
            sync_alerts(db, &entry, &eff, &settings, now)?;
        }
    }
    Ok(())
}

/// A zoned time skipped by daylight saving is rejected at input.
fn check_target(entry: &Entry, settings: &Settings) -> AppResult<()> {
    entry
        .target()
        .instant(settings.home_zone)
        .map(|_| ())
        .map_err(|e| AppError::new("invalid_date", e.to_string()))
}

fn ensure_unique_name(db: &Store, name: &str, own_id: Option<i64>) -> AppResult<()> {
    match db.template_by_name(name)? {
        Some(t) if Some(t.id) != own_id => Err(AppError::new(
            "conflict",
            format!("a template named \"{}\" already exists", t.name),
        )),
        _ => Ok(()),
    }
}

fn find_template(db: &Store, name: &str) -> AppResult<Template> {
    db.template_by_name(name.trim())?.ok_or_else(|| {
        AppError::new(
            "unknown_template",
            format!("no template named \"{}\"", name.trim()),
        )
    })
}

/// A new entry from the input's quick-add line, or its title and date.
/// The default template applies unless one is chosen.
fn new_entry_from(
    db: &Store,
    input: EntryInput,
    reference: NaiveDateTime,
    now: DateTime<Utc>,
) -> AppResult<(Entry, EntryInput)> {
    let ctx = ParseContext::default();
    let (title, date_text, target, offsets, template) = match &input.line {
        Some(line) => {
            let q = parse_quick_add(line, reference, &ctx)?;
            (q.title, q.date_text, q.target, q.offsets, q.template)
        }
        None => {
            let title = input.title.clone().unwrap_or_default();
            let Some(date) = input.date.clone() else {
                return Err(AppError::new("invalid_date", "an entry needs a date"));
            };
            let target = parse_date(&date, reference)?;
            (title, date.trim().to_string(), target, None, None)
        }
    };
    let template_id = match template {
        Some(name) => Some(find_template(db, &name)?.id),
        None => db.default_template()?.map(|t| t.id),
    };
    let entry = Entry {
        id: 0,
        title,
        date_text,
        target_local: target.local,
        has_time: target.has_time,
        zone: target.zone.map(|z| z.label().to_string()),
        note: String::new(),
        urls: Vec::new(),
        template_id,
        color: None,
        offsets,
        channels: None,
        priority: None,
        repeats_yearly: None,
        occurrence: 0,
        state: EntryState::Active,
        created_at: now,
        updated_at: now,
        trashed_at: None,
    };
    Ok((entry, input))
}

fn parse_date(text: &str, reference: NaiveDateTime) -> AppResult<ParsedExpr> {
    parse_expr(text.trim(), reference, &ParseContext::default()).map_err(|e| {
        AppError::new(
            "invalid_date",
            format!("invalid date \"{}\": {e}", text.trim()),
        )
    })
}

fn apply_entry_input(
    db: &Store,
    entry: &mut Entry,
    input: EntryInput,
    reference: NaiveDateTime,
) -> AppResult<()> {
    if let Some(title) = input.title {
        entry.title = title;
    }
    entry.title = entry.title.trim().to_string();
    if entry.title.is_empty() {
        return Err(AppError::new("missing_title", "an entry needs a title"));
    }
    if let Some(date) = input.date {
        let target = parse_date(&date, reference)?;
        entry.date_text = date.trim().to_string();
        entry.target_local = target.local;
        entry.has_time = target.has_time;
        entry.zone = target.zone.map(|z| z.label().to_string());
    }
    if let Some(note) = input.note {
        entry.note = note.trim().to_string();
    }
    if let Some(urls) = input.urls {
        entry.urls = urls
            .iter()
            .filter(|u| !u.trim().is_empty())
            .map(|u| validate_url(u))
            .collect::<Result<_, _>>()
            .map_err(|m| AppError::new("invalid_url", m))?;
    }
    if let Some(template) = input.template {
        entry.template_id = match template {
            Some(name) if !name.trim().is_empty() => Some(find_template(db, &name)?.id),
            _ => None,
        };
    }
    if let Some(color) = input.color {
        entry.color = color
            .filter(|c| !c.trim().is_empty())
            .map(|c| validate_color(&c))
            .transpose()
            .map_err(AppError::invalid)?;
    }
    if let Some(offsets) = input.offsets {
        entry.offsets = offsets
            .map(|o| parse_offsets(&o))
            .transpose()
            .map_err(|e| AppError::new("invalid_offsets", e.to_string()))?;
    }
    if let Some(channels) = input.channels {
        entry.channels = channels
            .map(|c| parse_channels(&c))
            .transpose()
            .map_err(|m| AppError::new("invalid_channel", m))?;
    }
    if let Some(priority) = input.priority {
        entry.priority = priority
            .map(|p| p.parse::<Priority>())
            .transpose()
            .map_err(AppError::invalid)?;
    }
    if let Some(repeats) = input.repeats_yearly {
        entry.repeats_yearly = repeats;
    }
    Ok(())
}

fn apply_template_input(t: &mut Template, input: TemplateInput) -> AppResult<()> {
    if let Some(name) = input.name {
        t.name = validate_template_name(&name).map_err(|m| AppError::new("invalid_template", m))?;
    }
    if let Some(offsets) = input.offsets {
        t.offsets =
            parse_offsets(&offsets).map_err(|e| AppError::new("invalid_offsets", e.to_string()))?;
    }
    if let Some(channels) = input.channels {
        t.channels = channels
            .map(|c| parse_channels(&c))
            .transpose()
            .map_err(|m| AppError::new("invalid_channel", m))?;
    }
    if let Some(color) = input.color {
        t.color = color
            .filter(|c| !c.trim().is_empty())
            .map(|c| validate_color(&c))
            .transpose()
            .map_err(AppError::invalid)?;
    }
    if let Some(priority) = input.priority {
        t.priority = priority.parse().map_err(AppError::invalid)?;
    }
    if let Some(repeats) = input.repeats_yearly {
        t.repeats_yearly = repeats;
    }
    Ok(())
}

/// Parses an IANA zone for settings, used by the web form too.
pub fn parse_home_zone(name: &str) -> Option<Tz> {
    ZoneTable::parse_iana(name.trim())
}
