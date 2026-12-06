//! Turning request fields into entries and templates, with validation.

use super::error::{AppError, AppResult};
use super::types::{EntryInput, TemplateInput};
use crate::model::{
    Channel, Entry, EntryState, Priority, Template, parse_channels, validate_color,
    validate_template_name, validate_url,
};
use crate::store::Store;
use chrono::{DateTime, NaiveDateTime, Utc};
use datekit_core::alert::{AlertOffset, parse_alert_list};
use datekit_core::date_expr::{ParseContext, ParsedExpr, parse_expr};
use datekit_core::quick_add::{QuickAdd, parse_quick_add};
use datekit_core::repeat::Repeat;

/// Offsets as typed: the day-of alert is implied unless `!0` skips it.
fn offsets(text: &str) -> AppResult<Vec<AlertOffset>> {
    parse_alert_list(text).map_err(|e| AppError::new("invalid_offsets", e.to_string()))
}

/// A repeat as typed: blank or "never" doesn't repeat.
fn repeat(text: &str) -> AppResult<Option<Repeat>> {
    let text = text.trim();
    if text.is_empty() || text.eq_ignore_ascii_case("never") {
        return Ok(None);
    }
    text.parse()
        .map(Some)
        .map_err(|e: datekit_core::repeat::RepeatError| {
            AppError::new("invalid_repeat", e.to_string())
        })
}

/// The longest group name, in characters.
const GROUP_MAX: usize = 40;

/// A group name as typed: trimmed; blank is ungrouped.
pub(super) fn group(text: Option<String>) -> AppResult<Option<String>> {
    let name = text.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    if name.as_ref().is_some_and(|n| n.chars().count() > GROUP_MAX) {
        let message = format!("a group name can be at most {GROUP_MAX} characters");
        return Err(AppError::new("invalid_group", message));
    }
    Ok(name)
}

/// The older yes/no repeat.
fn yearly(yes: bool) -> Option<Repeat> {
    yes.then_some(Repeat::YEARLY)
}

fn channels(text: &str) -> AppResult<Vec<Channel>> {
    parse_channels(text).map_err(|m| AppError::new("invalid_channel", m))
}

/// A color, or `None` for blank.
fn color(text: Option<String>) -> AppResult<Option<String>> {
    text.filter(|c| !c.trim().is_empty())
        .map(|c| validate_color(&c))
        .transpose()
        .map_err(AppError::invalid)
}

/// How entry dates are read: dcalc's rules, plus bare 24-hour times
/// (`0900`), which people type for events far more often than a year.
fn context() -> ParseContext {
    ParseContext {
        bare_times: true,
        ..ParseContext::default()
    }
}

fn parse_date(text: &str, reference: NaiveDateTime) -> AppResult<ParsedExpr> {
    parse_expr(text.trim(), reference, &context()).map_err(|e| {
        AppError::new(
            "invalid_date",
            format!("invalid date \"{}\": {e}", text.trim()),
        )
    })
}

pub fn find_template(db: &Store, name: &str) -> AppResult<Template> {
    db.template_by_name(name.trim())?.ok_or_else(|| {
        AppError::new(
            "unknown_template",
            format!("no template named \"{}\"", name.trim()),
        )
    })
}

pub fn ensure_unique_name(db: &Store, name: &str, own_id: Option<i64>) -> AppResult<()> {
    match db.template_by_name(name)? {
        Some(t) if Some(t.id) != own_id => Err(AppError::new(
            "conflict",
            format!("a template named \"{}\" already exists", t.name),
        )),
        _ => Ok(()),
    }
}

/// A new, unsaved entry from the input's quick-add line, or its title
/// and date. With no `#template` it follows the default template.
pub fn new_entry(
    db: &Store,
    input: &EntryInput,
    reference: NaiveDateTime,
    now: DateTime<Utc>,
) -> AppResult<Entry> {
    let QuickAdd {
        title,
        date_text,
        target,
        offsets,
        template,
        repeat,
        group,
    } = parse_input(input, reference)?;
    let template_id = match template {
        Some(name) => Some(find_template(db, &name)?.id),
        None => None,
    };
    Ok(Entry {
        id: 0,
        title,
        date_text,
        target_local: target.local,
        current_local: target.local,
        has_time: target.has_time,
        zone: target.zone.map(|z| z.label().to_string()),
        note: String::new(),
        urls: Vec::new(),
        template_id,
        color: None,
        offsets,
        channels: None,
        priority: None,
        repeat: repeat.map(Some),
        group,
        occurrence: 0,
        state: EntryState::Active,
        created_at: now,
        updated_at: now,
        trashed_at: None,
    })
}

/// The quick-add line, or the title and date fields when there's no line.
fn parse_input(input: &EntryInput, reference: NaiveDateTime) -> AppResult<QuickAdd> {
    if let Some(line) = &input.line {
        return Ok(parse_quick_add(line, reference, &context())?);
    }
    let Some(date) = &input.date else {
        return Err(AppError::new("invalid_date", "an entry needs a date"));
    };
    Ok(QuickAdd {
        title: input.title.clone().unwrap_or_default(),
        date_text: date.trim().to_string(),
        target: parse_date(date, reference)?,
        offsets: None,
        template: None,
        repeat: None,
        group: None,
    })
}

/// Applies the input's fields (not `line`) to `entry`.
pub fn apply_entry_input(
    db: &Store,
    entry: &mut Entry,
    mut input: EntryInput,
    reference: NaiveDateTime,
) -> AppResult<()> {
    if let Some(title) = input.title.take() {
        entry.title = title;
    }
    entry.title = entry.title.trim().to_string();
    if entry.title.is_empty() {
        return Err(AppError::new("missing_title", "an entry needs a title"));
    }
    if let Some(date) = input.date.take() {
        let target = parse_date(&date, reference)?;
        entry.date_text = date.trim().to_string();
        entry.target_local = target.local;
        entry.current_local = target.local;
        entry.has_time = target.has_time;
        entry.zone = target.zone.map(|z| z.label().to_string());
    }
    if let Some(note) = input.note.take() {
        entry.note = note.trim().to_string();
    }
    if let Some(value) = input.group.take() {
        entry.group = group(value)?;
    }
    if let Some(urls) = input.urls.take() {
        entry.urls = urls
            .iter()
            .filter(|u| !u.trim().is_empty())
            .map(|u| validate_url(u))
            .collect::<Result<_, _>>()
            .map_err(|m| AppError::new("invalid_url", m))?;
    }
    apply_overrides(db, entry, input)
}

/// The per-entry overrides of template values.
fn apply_overrides(db: &Store, entry: &mut Entry, input: EntryInput) -> AppResult<()> {
    if let Some(template) = input.template {
        entry.template_id = match template.filter(|n| !n.trim().is_empty()) {
            Some(name) => Some(find_template(db, &name)?.id),
            None => None,
        };
    }
    if let Some(value) = input.color {
        entry.color = color(value)?;
    }
    if let Some(value) = input.offsets {
        entry.offsets = value.as_deref().map(offsets).transpose()?;
    }
    if let Some(value) = input.channels {
        entry.channels = value.as_deref().map(channels).transpose()?;
    }
    if let Some(value) = input.priority {
        entry.priority = value
            .map(|p| p.parse::<Priority>())
            .transpose()
            .map_err(AppError::invalid)?;
    }
    if let Some(value) = input.repeats_yearly {
        entry.repeat = value.map(yearly);
    }
    if let Some(value) = input.repeat {
        entry.repeat = value.as_deref().map(repeat).transpose()?;
    }
    Ok(())
}

pub fn apply_template_input(t: &mut Template, input: TemplateInput) -> AppResult<()> {
    if let Some(name) = input.name {
        t.name = validate_template_name(&name).map_err(|m| AppError::new("invalid_template", m))?;
    }
    if let Some(value) = input.offsets {
        t.offsets = offsets(&value)?;
    }
    if let Some(value) = input.channels {
        t.channels = value.as_deref().map(channels).transpose()?;
    }
    if let Some(value) = input.color {
        t.color = color(value)?;
    }
    if let Some(priority) = input.priority {
        t.priority = priority.parse().map_err(AppError::invalid)?;
    }
    if let Some(yes) = input.repeats_yearly {
        t.repeat = yearly(yes);
    }
    if let Some(value) = input.repeat {
        t.repeat = repeat(&value)?;
    }
    Ok(())
}

/// Default channels from settings input.
pub fn settings_channels(text: &str) -> AppResult<Vec<Channel>> {
    channels(text)
}
