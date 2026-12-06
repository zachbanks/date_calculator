//! The countdown application: every operation the API performs, plus the
//! scheduler tick. Time comes only from the injected clock.

mod calendar;
mod error;
mod input;
mod notify;
mod order;
mod types;

pub use error::{AppError, AppResult};
pub use notify::{NotifyInput, NotifyView, SecretChange, Source};
pub use types::{
    EntryInput, ParseInput, ParseResult, QuickAddPreview, SettingsInput, SettingsView,
    TemplateInput, TemplateView,
};

use crate::clock::Clock;
use crate::model::{AlertStatus, Entry, EntryState, Priority, Settings, Template};
use crate::schedule::{
    self, Due, TRASH_KEEP, advance_occurrence, classify, effective, plan, record_outcome, refresh,
    refresh_all,
};
use crate::sender::{NotifyConfig, SendOutcome, Senders};
use crate::store::Store;
use crate::view::{AlertView, EntryView, TargetView, countdown};
use chrono::{DateTime, NaiveDateTime, NaiveTime, Utc};
use datekit_core::calc::{CalcRequest, ClockStyle, calculate};
use datekit_core::date_expr::ParseContext;
use datekit_core::duration::OutputFormat;
use datekit_core::zone::ZoneTable;
use input::{
    apply_entry_input, apply_template_input, ensure_unique_name, new_entry, settings_channels,
};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use tokio::sync::Notify;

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
    senders: RwLock<Senders>,
    /// Server-environment sender details; `Some` once the senders are
    /// built from settings (see `with_configured_senders`).
    env_notify: Option<NotifyConfig>,
    pub config: AppConfig,
    wake: Notify,
    /// One tick at a time; false until the first tick after an upgrade
    /// has re-planned every entry's alerts.
    tick_lock: tokio::sync::Mutex<bool>,
}

impl App {
    pub fn new(store: Store, clock: Arc<dyn Clock>, senders: Senders, config: AppConfig) -> App {
        let planned = !store.upgraded();
        App {
            store: Mutex::new(store),
            clock,
            senders: RwLock::new(senders),
            env_notify: None,
            config,
            wake: Notify::new(),
            tick_lock: tokio::sync::Mutex::new(planned),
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

    /// The current wall-clock time in the home zone; relative dates
    /// resolve against it.
    fn reference(&self, settings: &Settings) -> NaiveDateTime {
        self.now().with_timezone(&settings.home_zone).naive_local()
    }

    // ----- settings -----

    /// The home time zone from Settings.
    pub fn home_zone(&self) -> AppResult<chrono_tz::Tz> {
        Ok(self.db().settings()?.home_zone)
    }

    pub fn settings_view(&self) -> AppResult<SettingsView> {
        let s = self.db().settings()?;
        Ok(SettingsView {
            home_zone: s.home_zone.name().to_string(),
            alert_time: s.alert_time.format("%H:%M").to_string(),
            default_channels: s.default_channels,
        })
    }

    pub fn update_settings(&self, input: SettingsInput) -> AppResult<SettingsView> {
        let db = self.db();
        let mut s = db.settings()?;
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
            s.default_channels = settings_channels(&channels)?;
        }
        db.save_settings(&s)?;
        refresh_all(&db, self.now())?;
        drop(db);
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
        if input.name.is_none() || input.offsets.is_none() {
            return Err(AppError::invalid("a template needs a name and offsets"));
        }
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
        apply_template_input(&mut t, input)?;
        let id = {
            let db = self.db();
            ensure_unique_name(&db, &t.name, None)?;
            db.save_template(&t)?
        };
        self.template(id)
    }

    /// Changes a template; its entries' alerts follow.
    pub fn update_template(&self, id: i64, input: TemplateInput) -> AppResult<TemplateView> {
        self.change_templates(|db| {
            let mut t = db
                .template(id)?
                .ok_or_else(|| AppError::not_found("template"))?;
            apply_template_input(&mut t, input)?;
            ensure_unique_name(db, &t.name, Some(id))?;
            db.save_template(&t)?;
            Ok(())
        })?;
        self.template(id)
    }

    /// Makes a template the default; entries without a template follow.
    pub fn set_default_template(&self, id: i64) -> AppResult<TemplateView> {
        self.change_templates(|db| {
            db.template(id)?
                .ok_or_else(|| AppError::not_found("template"))?;
            Ok(db.set_default_template(id)?)
        })?;
        self.template(id)
    }

    /// Deletes a template. Its entries follow the default template.
    pub fn delete_template(&self, id: i64) -> AppResult<()> {
        self.change_templates(|db| {
            let t = db
                .template(id)?
                .ok_or_else(|| AppError::not_found("template"))?;
            if t.is_default {
                return Err(AppError::new(
                    "conflict",
                    "this is the default template; make another one the default first",
                ));
            }
            Ok(db.delete_template(id)?)
        })
    }

    /// Runs a template change, then refreshes every active entry: any of
    /// them may use the changed template, directly or as the default.
    fn change_templates(&self, change: impl FnOnce(&mut Store) -> AppResult<()>) -> AppResult<()> {
        let mut db = self.db();
        change(&mut db)?;
        refresh_all(&db, self.now())?;
        drop(db);
        self.poke();
        Ok(())
    }

    // ----- entries -----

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

    /// Entries in `state`. Active ones are soonest first; trashed ones
    /// most recently trashed first; the rest most recent first.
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
            EntryState::Active => order::apply(&db, &mut views)?,
            EntryState::Trashed => views.sort_by_key(|v| std::cmp::Reverse(v.trashed_at)),
            _ => views.reverse(),
        }
        Ok(views)
    }

    pub fn create_entry(&self, mut input: EntryInput) -> AppResult<EntryView> {
        let id = {
            let db = self.db();
            let settings = db.settings()?;
            let reference = self.reference(&settings);
            let mut entry = new_entry(&db, &input, reference, self.now())?;
            input.line = None;
            apply_entry_input(&db, &mut entry, input, reference)?;
            check_target(&entry, &settings)?;
            refresh(&db, &mut entry, &settings, self.now())?;
            entry.id
        };
        self.poke();
        self.entry(id)
    }

    pub fn update_entry(&self, id: i64, input: EntryInput) -> AppResult<EntryView> {
        if input.line.is_some() {
            return Err(AppError::invalid("\"line\" is only for creating entries"));
        }
        self.change_entry(id, |db, entry, settings| {
            let date_changed = input.date.is_some();
            apply_entry_input(db, entry, input, self.reference(settings))?;
            check_target(entry, settings)?;
            if date_changed {
                // A new date starts over; a finished entry counts down
                // again if the date is still ahead.
                entry.occurrence = 0;
                if entry.state == EntryState::Done {
                    entry.state = EntryState::Active;
                }
            }
            Ok(())
        })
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

    fn set_state(&self, id: i64, state: EntryState) -> AppResult<EntryView> {
        let now = self.now();
        self.change_entry(id, |_, entry, _| {
            entry.state = state;
            entry.trashed_at = (state == EntryState::Trashed).then_some(now);
            Ok(())
        })
    }

    /// Loads an entry, applies `change`, then saves it and refreshes its
    /// alerts.
    fn change_entry(
        &self,
        id: i64,
        change: impl FnOnce(&Store, &mut Entry, &Settings) -> AppResult<()>,
    ) -> AppResult<EntryView> {
        {
            let db = self.db();
            let settings = db.settings()?;
            let mut entry = db.entry(id)?.ok_or_else(|| AppError::not_found("entry"))?;
            change(&db, &mut entry, &settings)?;
            entry.updated_at = self.now();
            refresh(&db, &mut entry, &settings, self.now())?;
        }
        self.poke();
        self.entry(id)
    }

    // ----- preview and calculator -----

    pub fn parse(&self, input: ParseInput) -> AppResult<ParseResult> {
        if let Some(line) = &input.line {
            return self
                .preview_line(line)
                .map(|p| ParseResult::Entry(Box::new(p)));
        }
        let tokens = calc_tokens(&input)?;
        let settings = self.db().settings()?;
        let clock = match input.clock.as_deref() {
            Some("12h") => ClockStyle::Hour12,
            _ => ClockStyle::Hour24,
        };
        let output = calculate(&CalcRequest {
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
        let input = EntryInput {
            line: Some(line.to_string()),
            ..EntryInput::default()
        };
        let mut entry = new_entry(&db, &input, self.reference(&settings), now)?;
        check_target(&entry, &settings)?;
        let eff = effective(&db, &entry, &settings)?;
        if eff.repeats_yearly {
            advance_occurrence(&mut entry, &settings, now);
        }
        let target = entry.target();
        let alerts = plan(&entry, &eff, &settings)
            .iter()
            .map(|p| AlertView::new(&p.to_alert(&entry, now), entry.has_time, settings.home_zone))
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
        let mut planned = self.tick_lock.lock().await;
        let now = self.now();
        let due = {
            let db = self.db();
            db.purge_trash(now - TRASH_KEEP)?;
            db.due_alerts(now)?
        };
        for alert in due {
            self.deliver(alert, now).await?;
        }
        let db = self.db();
        if !*planned {
            // After an upgrade, re-plan every entry's alerts so migrated
            // alert lists apply. Done after delivery, so nothing already
            // due is dropped by an entry moving to Done first.
            refresh_all(&db, now)?;
            *planned = true;
        }
        let settings = db.settings()?;
        schedule::roll_finished(&db, &settings, now)?;
        Ok(schedule::next_wake(&db, &settings)?)
    }

    /// Sends one due alert (or marks it missed) and records the outcome.
    async fn deliver(&self, mut alert: crate::model::Alert, now: DateTime<Utc>) -> AppResult<()> {
        let (entry, eff, settings) = {
            let db = self.db();
            let Some(entry) = db.entry(alert.entry_id)? else {
                return Ok(());
            };
            let settings = db.settings()?;
            (entry.clone(), effective(&db, &entry, &settings)?, settings)
        };
        match classify(&alert, now) {
            Due::Missed => alert.status = AlertStatus::Missed,
            Due::Send { late } => {
                alert.late = late;
                let message =
                    schedule::message(&entry, &eff, &alert, &settings, &self.config.public_url);
                let outcome = match self.sender(alert.channel) {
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
        Ok(self.db().update_alert(&alert)?)
    }
}

/// The calculator's words, as dcalc would get them.
fn calc_tokens(input: &ParseInput) -> AppResult<Vec<String>> {
    if let Some(expr) = &input.expr {
        let tokens: Vec<String> = expr.split_whitespace().map(String::from).collect();
        if tokens.is_empty() {
            return Err(AppError::new("invalid_date", "enter a date expression"));
        }
        return Ok(tokens);
    }
    let filled = |v: &Option<String>| v.as_ref().filter(|s| !s.trim().is_empty()).cloned();
    let Some(end) = filled(&input.end) else {
        return Err(AppError::new("invalid_date", "enter an end date"));
    };
    let mut tokens: Vec<String> = filled(&input.start).into_iter().collect();
    tokens.push(end);
    if let Some(zone) = filled(&input.in_zone) {
        tokens.push("in".into());
        tokens.push(zone.trim().into());
    }
    Ok(tokens)
}

/// A zoned time skipped by daylight saving is rejected at input.
fn check_target(entry: &Entry, settings: &Settings) -> AppResult<()> {
    entry
        .target()
        .instant(settings.home_zone)
        .map(|_| ())
        .map_err(|e| AppError::new("invalid_date", e.to_string()))
}
