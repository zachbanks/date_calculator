//! Loading the optional TOML config file: user-defined date-keyword
//! aliases (e.g. `"2moro" = "tomorrow"`) and time zone abbreviations,
//! layered on top of the built-ins without recompiling.
//!
//! Config file format:
//!
//! ```toml
//! [aliases]
//! 2moro = "tomorrow"
//! yst = "yesterday"
//!
//! [zones]
//! IST = "Asia/Jerusalem"
//! ```
//!
//! Each alias value must be one of the canonical keyword names
//! `"today"`, `"yesterday"`, or `"tomorrow"` (case-insensitive). Each
//! zone value must be an IANA time zone name.

use datekit_core::date_expr::{ParseContext, RelativeDay};
use datekit_core::zone::ZoneTable;
use serde::Deserialize;
use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Deserialize)]
struct RawConfig {
    #[serde(default)]
    aliases: HashMap<String, String>,
    #[serde(default)]
    zones: HashMap<String, String>,
}

/// Everything the config file controls.
#[derive(Clone, Debug, Default)]
pub struct Config {
    /// Keyword aliases and zone abbreviations, built-ins plus the file's.
    pub parse: ParseContext,
}

/// Errors that can occur while loading or parsing a config file.
#[derive(Debug)]
pub enum ConfigError {
    /// The file couldn't be read (permissions, not found when explicitly
    /// requested, etc.).
    Io(std::io::Error),
    /// The file's contents weren't valid TOML.
    Toml(toml::de::Error),
    /// An alias's value wasn't one of the canonical keyword names.
    UnknownKeyword { alias: String, value: String },
    /// A zone abbreviation's value wasn't an IANA time zone name.
    UnknownZone { abbreviation: String, value: String },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::Io(e) => write!(f, "could not read config file: {e}"),
            ConfigError::Toml(e) => write!(f, "could not parse config file: {e}"),
            ConfigError::UnknownKeyword { alias, value } => write!(
                f,
                "alias \"{alias}\" points at \"{value}\", which isn't \
                 \"today\", \"yesterday\", or \"tomorrow\""
            ),
            ConfigError::UnknownZone {
                abbreviation,
                value,
            } => write!(
                f,
                "zone \"{abbreviation}\" points at \"{value}\", which isn't an IANA \
                 time zone name"
            ),
        }
    }
}

impl std::error::Error for ConfigError {}

impl From<std::io::Error> for ConfigError {
    fn from(e: std::io::Error) -> Self {
        ConfigError::Io(e)
    }
}

impl From<toml::de::Error> for ConfigError {
    fn from(e: toml::de::Error) -> Self {
        ConfigError::Toml(e)
    }
}

/// The config file path used when the user doesn't pass `--config`
/// explicitly: `$DATE_CALCULATOR_CONFIG`, else
/// `$XDG_CONFIG_HOME/date_calculator/config.toml`, else
/// `$HOME/.config/date_calculator/config.toml`. Returns `None` only if
/// none of those environment variables are set.
pub fn default_config_path() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("DATE_CALCULATOR_CONFIG") {
        return Some(PathBuf::from(explicit));
    }
    let config_home = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|_| std::env::var("HOME").map(|home| PathBuf::from(home).join(".config")))
        .ok()?;
    Some(config_home.join("date_calculator").join("config.toml"))
}

/// Loads the built-in aliases, then layers the default config file's
/// aliases on top if one exists at [`default_config_path`]. A missing
/// file (or no resolvable default path) is not an error — the config file
/// is optional.
pub fn load_default() -> Result<Config, ConfigError> {
    match default_config_path() {
        Some(path) if path.exists() => load_from_file(&path),
        _ => Ok(Config::default()),
    }
}

/// Loads the built-in aliases, then layers `path`'s aliases on top. Unlike
/// [`load_default`], a missing file here *is* an error, since the caller
/// asked for this specific path explicitly (e.g. via `--config`).
pub fn load_from_file(path: &Path) -> Result<Config, ConfigError> {
    let source = std::fs::read_to_string(path)?;
    load_from_str(&source)
}

/// Loads the built-in aliases, then layers on top the `[aliases]` table
/// parsed from `source`. Split out from [`load_from_file`] so the parsing
/// logic can be unit tested without touching the filesystem.
fn load_from_str(source: &str) -> Result<Config, ConfigError> {
    let raw: RawConfig = toml::from_str(source)?;

    let mut config = Config::default();
    let aliases = &mut config.parse.aliases;
    for (alias, value) in raw.aliases {
        let keyword = RelativeDay::from_canonical_name(&value).ok_or_else(|| {
            ConfigError::UnknownKeyword {
                alias: alias.clone(),
                value: value.clone(),
            }
        })?;
        aliases.insert(alias.to_lowercase(), keyword);
    }
    for (abbreviation, value) in raw.zones {
        let tz = ZoneTable::parse_iana(&value).ok_or_else(|| ConfigError::UnknownZone {
            abbreviation: abbreviation.clone(),
            value: value.clone(),
        })?;
        config.parse.zones.insert(&abbreviation, tz);
    }
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use std::io::Write;

    fn reference() -> chrono::NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 7, 8)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap()
    }

    #[test]
    fn empty_source_yields_only_builtins() {
        let aliases = &load_from_str("").unwrap().parse.aliases;
        // "td" is a built-in; resolving it should work with no config.
        assert_eq!(
            datekit_core::date_expr::parse_date_expr_with_aliases("td", reference(), aliases)
                .unwrap(),
            reference()
        );
    }

    #[test]
    fn custom_alias_is_added() {
        let aliases = &load_from_str(
            r#"
            [aliases]
            2moro = "tomorrow"
            "#,
        )
        .unwrap()
        .parse
        .aliases;
        assert_eq!(
            datekit_core::date_expr::parse_date_expr_with_aliases("2moro", reference(), aliases)
                .unwrap(),
            reference() + chrono::Duration::days(1)
        );
    }

    #[test]
    fn alias_value_is_case_insensitive() {
        let aliases = &load_from_str(
            r#"
            [aliases]
            yh = "Yesterday"
            "#,
        )
        .unwrap()
        .parse
        .aliases;
        assert_eq!(
            datekit_core::date_expr::parse_date_expr_with_aliases("yh", reference(), aliases)
                .unwrap(),
            reference() - chrono::Duration::days(1)
        );
    }

    #[test]
    fn unknown_keyword_value_is_an_error() {
        let err = load_from_str(
            r#"
            [aliases]
            oops = "nextweek"
            "#,
        )
        .unwrap_err();
        assert!(matches!(err, ConfigError::UnknownKeyword { .. }));
    }

    #[test]
    fn malformed_toml_is_an_error() {
        let err = load_from_str("not valid toml [[[").unwrap_err();
        assert!(matches!(err, ConfigError::Toml(_)));
    }

    #[test]
    fn load_from_file_reads_and_merges() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        writeln!(file, "[aliases]\n2moro = \"tomorrow\"").unwrap();

        let aliases = &load_from_file(file.path()).unwrap().parse.aliases;
        assert_eq!(
            datekit_core::date_expr::parse_date_expr_with_aliases("2moro", reference(), aliases)
                .unwrap(),
            reference() + chrono::Duration::days(1)
        );
    }

    #[test]
    fn zone_abbreviations_are_added_or_repointed() {
        let config = load_from_str(
            r#"
            [zones]
            CST = "Asia/Shanghai"
            "#,
        )
        .unwrap();
        let zone = config.parse.zones.parse("cst").unwrap();
        let local = reference() + chrono::Duration::hours(9);
        assert_eq!(
            zone.to_utc(local).unwrap().naive_utc(),
            reference() + chrono::Duration::hours(1)
        );
    }

    #[test]
    fn unknown_zone_value_is_an_error() {
        let err = load_from_str("[zones]\nXST = \"Mars/Base\"").unwrap_err();
        assert!(matches!(err, ConfigError::UnknownZone { .. }));
    }

    #[test]
    fn load_from_file_missing_path_is_an_error() {
        let err = load_from_file(Path::new("/nonexistent/does-not-exist.toml")).unwrap_err();
        assert!(matches!(err, ConfigError::Io(_)));
    }
}
