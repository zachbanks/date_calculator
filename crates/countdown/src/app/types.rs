//! Request and response types of the [`super::App`] operations.

use crate::model::{Channel, Template};
use crate::view::{AlertView, Countdown, TargetView};
use serde::{Deserialize, Deserializer, Serialize};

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
    /// A template name; `null` follows the default template.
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
    /// A repeat: "2w", "3mo", "yearly". "" or "never" never repeats;
    /// `null` follows the template.
    #[serde(default, deserialize_with = "nullable")]
    pub repeat: Option<Option<String>>,
    /// The older yes/no form of `repeat`: `true` is every year.
    #[serde(default, deserialize_with = "nullable")]
    pub repeats_yearly: Option<Option<bool>>,
    /// The group shown on the board; "" or `null` is ungrouped.
    #[serde(default, deserialize_with = "nullable")]
    pub group: Option<Option<String>>,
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
    /// A repeat ("2w", "1y"); "" or "never" never repeats.
    pub repeat: Option<String>,
    /// The older yes/no form of `repeat`.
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
    /// Short form, e.g. "1y"; `None` doesn't repeat.
    pub repeat: Option<String>,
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
            repeat: t.repeat.map(|r| r.to_string()),
            is_default: t.is_default,
        }
    }
}

/// A quick-add line as it would be saved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct QuickAddPreview {
    pub title: String,
    pub date_text: String,
    pub target: TargetView,
    pub countdown: Countdown,
    pub template: Option<String>,
    pub group: Option<String>,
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
