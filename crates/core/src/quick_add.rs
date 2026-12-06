//! The quick-add line: one line of text that names a countdown, e.g.
//! `Dentist recall 11/24/2026+90d @30d,7d #renewal`.
//!
//! Grammar, left to right:
//!
//! 1. A title.
//! 2. A date expression in full dcalc syntax, with an optional time zone.
//!    The date is the longest valid expression at the end of the line
//!    (before any options). A `;` forces the split: everything before it
//!    is the title, everything after it is the date.
//! 3. Options, at the end: `@<offsets>` (alert offsets, see
//!    [`crate::alert::parse_alert_list`]; the day-of alert is implied),
//!    `*<repeat>` (see [`crate::repeat`]: `*2w`, `*monthly`),
//!    `/<group>` and `#<template>`. A bare `@` is still dcalc's time connector
//!    (`td @ 9am`), not an option.

use crate::alert::{AlertOffset, AlertOffsetError, parse_alert_list};
use crate::date_expr::{DateExprError, ParseContext, ParsedExpr, parse_expr};
use crate::repeat::{Repeat, RepeatError};
use chrono::NaiveDateTime;
use std::fmt;

/// A parsed quick-add line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickAdd {
    pub title: String,
    /// The date expression as typed, so it can be shown and re-edited.
    pub date_text: String,
    pub target: ParsedExpr,
    /// `@` offsets, if any were given.
    pub offsets: Option<Vec<AlertOffset>>,
    /// `#` template name, if one was given.
    pub template: Option<String>,
    /// `*` repeat, if one was given.
    pub repeat: Option<Repeat>,
    /// `/` group name, if one was given.
    pub group: Option<String>,
}

/// Why a quick-add line couldn't be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuickAddError {
    /// No title before the date.
    NoTitle,
    /// No valid date expression at the end of the line.
    NoDate(String),
    /// The date part (after `;`, or a zone problem) didn't parse.
    BadDate {
        text: String,
        error: DateExprError,
    },
    BadOffsets(AlertOffsetError),
    BadRepeat(RepeatError),
    /// `#` with no name, or a name with characters other than letters,
    /// digits, `-` and `_`.
    BadTemplate,
    /// `/` with no name, or a name with characters other than letters,
    /// digits, `-` and `_`.
    BadGroup,
}

impl fmt::Display for QuickAddError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            QuickAddError::NoTitle => write!(f, "add a title before the date"),
            QuickAddError::NoDate(line) => {
                write!(f, "could not find a date at the end of \"{line}\"")
            }
            QuickAddError::BadDate { text, error } => {
                write!(f, "invalid date \"{text}\": {error}")
            }
            QuickAddError::BadOffsets(e) => write!(f, "{e}"),
            QuickAddError::BadRepeat(e) => write!(f, "{e}"),
            QuickAddError::BadTemplate => {
                write!(f, "a template name needs letters, digits, - or _ after #")
            }
            QuickAddError::BadGroup => {
                write!(f, "a group name needs letters, digits, - or _ after /")
            }
        }
    }
}

impl std::error::Error for QuickAddError {}

/// Parses a quick-add line. `reference` is "now" in the home zone.
pub fn parse_quick_add(
    line: &str,
    reference: NaiveDateTime,
    ctx: &ParseContext,
) -> Result<QuickAdd, QuickAddError> {
    let Options {
        body,
        offsets,
        template,
        repeat,
        group,
    } = split_options(line)?;

    let (title, date_text, target) = match body.split_once(';') {
        Some((title, date_text)) => {
            let date_text = date_text.trim();
            let target =
                parse_expr(date_text, reference, ctx).map_err(|error| QuickAddError::BadDate {
                    text: date_text.to_string(),
                    error,
                })?;
            (title.trim().to_string(), date_text.to_string(), target)
        }
        None => split_title_and_date(&body, reference, ctx)?,
    };

    if title.is_empty() {
        return Err(QuickAddError::NoTitle);
    }
    Ok(QuickAdd {
        title,
        date_text,
        target,
        offsets,
        template,
        repeat,
        group,
    })
}

/// The line split into its body and its trailing options.
struct Options {
    body: String,
    offsets: Option<Vec<AlertOffset>>,
    template: Option<String>,
    repeat: Option<Repeat>,
    group: Option<String>,
}

/// A `#template` or `/group` name: letters, digits, `-` and `_`.
fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
}

/// Strips trailing `@offsets`, `*repeat` and `#template` words off the line.
fn split_options(line: &str) -> Result<Options, QuickAddError> {
    let mut words: Vec<&str> = line.split_whitespace().collect();
    let mut raw_offsets: Option<Vec<&str>> = None;
    let mut template = None;
    let mut repeat = None;
    let mut group = None;

    while let Some(&last) = words.last() {
        if let Some(list) = last.strip_prefix('@').filter(|l| !l.is_empty()) {
            raw_offsets.get_or_insert_with(Vec::new).push(list);
        } else if let Some(text) = last.strip_prefix('*') {
            repeat = Some(text.parse().map_err(QuickAddError::BadRepeat)?);
        } else if let Some(name) = last.strip_prefix('#') {
            if !is_name(name) {
                return Err(QuickAddError::BadTemplate);
            }
            template = Some(name.to_string());
        } else if let Some(name) = last.strip_prefix('/') {
            if !is_name(name) {
                return Err(QuickAddError::BadGroup);
            }
            group = Some(name.to_string());
        } else {
            break;
        }
        words.pop();
    }

    // The day-of alert is implied unless an `@` list skips it with `!0`.
    let offsets = raw_offsets
        .map(|lists| parse_alert_list(&lists.join(",")))
        .transpose()
        .map_err(QuickAddError::BadOffsets)?;
    Ok(Options {
        body: words.join(" "),
        offsets,
        template,
        repeat,
        group,
    })
}

/// Finds the longest suffix of `body` that is a valid date expression.
fn split_title_and_date(
    body: &str,
    reference: NaiveDateTime,
    ctx: &ParseContext,
) -> Result<(String, String, ParsedExpr), QuickAddError> {
    let words: Vec<&str> = body.split_whitespace().collect();
    let mut telling_error = None;

    for start in 1..words.len() {
        let date_text = words[start..].join(" ");
        match parse_expr(&date_text, reference, ctx) {
            Ok(target) => return Ok((words[..start].join(" "), date_text, target)),
            Err(
                error @ (DateExprError::UnknownZone(_)
                | DateExprError::ZoneWithoutTime(_)
                | DateExprError::NonexistentTime(_)),
            ) if telling_error.is_none() => {
                telling_error = Some(QuickAddError::BadDate {
                    text: date_text,
                    error,
                });
            }
            Err(_) => {}
        }
    }

    if parse_expr(body, reference, ctx).is_ok() {
        return Err(QuickAddError::NoTitle);
    }
    Err(telling_error.unwrap_or_else(|| QuickAddError::NoDate(body.to_string())))
}
