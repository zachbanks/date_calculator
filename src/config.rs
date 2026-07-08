//! Loading user-defined date-keyword aliases from an optional TOML config
//! file, so users can add shortcuts (e.g. `"2moro" = "tomorrow"`) or
//! repoint built-in ones without recompiling.
//!
//! Config file format:
//!
//! ```toml
//! [aliases]
//! 2moro = "tomorrow"
//! yst = "yesterday"
//! ```
//!
//! Each value must be one of the canonical keyword names `"today"`,
//! `"yesterday"`, or `"tomorrow"` (case-insensitive).

use crate::date_expr::{KeywordAliases, RelativeDay};
use serde::Deserialize;
use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Deserialize)]
struct RawConfig {
    #[serde(default)]
    aliases: HashMap<String, String>,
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
pub fn load_default() -> Result<KeywordAliases, ConfigError> {
    match default_config_path() {
        Some(path) if path.exists() => load_from_file(&path),
        _ => Ok(KeywordAliases::default()),
    }
}

/// Loads the built-in aliases, then layers `path`'s aliases on top. Unlike
/// [`load_default`], a missing file here *is* an error, since the caller
/// asked for this specific path explicitly (e.g. via `--config`).
pub fn load_from_file(path: &Path) -> Result<KeywordAliases, ConfigError> {
    let source = std::fs::read_to_string(path)?;
    load_from_str(&source)
}

/// Loads the built-in aliases, then layers on top the `[aliases]` table
/// parsed from `source`. Split out from [`load_from_file`] so the parsing
/// logic can be unit tested without touching the filesystem.
fn load_from_str(source: &str) -> Result<KeywordAliases, ConfigError> {
    let raw: RawConfig = toml::from_str(source)?;

    let mut aliases = KeywordAliases::default();
    for (alias, value) in raw.aliases {
        let keyword = RelativeDay::from_canonical_name(&value).ok_or_else(|| {
            ConfigError::UnknownKeyword {
                alias: alias.clone(),
                value: value.clone(),
            }
        })?;
        aliases.insert(alias.to_lowercase(), keyword);
    }
    Ok(aliases)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use std::io::Write;

    fn reference() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 7, 8).unwrap()
    }

    /// `reference()` is a `NaiveDate`, but `parse_date_expr_with_aliases`
    /// returns a `NaiveDateTime` (time defaults to midnight when unspecified).
    fn midnight(date: NaiveDate) -> chrono::NaiveDateTime {
        date.and_hms_opt(0, 0, 0).unwrap()
    }

    #[test]
    fn empty_source_yields_only_builtins() {
        let aliases = load_from_str("").unwrap();
        // "td" is a built-in; resolving it should work with no config.
        assert_eq!(
            crate::date_expr::parse_date_expr_with_aliases("td", reference(), &aliases).unwrap(),
            midnight(reference())
        );
    }

    #[test]
    fn custom_alias_is_added() {
        let aliases = load_from_str(
            r#"
            [aliases]
            2moro = "tomorrow"
            "#,
        )
        .unwrap();
        assert_eq!(
            crate::date_expr::parse_date_expr_with_aliases("2moro", reference(), &aliases)
                .unwrap(),
            midnight(reference() + chrono::Duration::days(1))
        );
    }

    #[test]
    fn alias_value_is_case_insensitive() {
        let aliases = load_from_str(
            r#"
            [aliases]
            yh = "Yesterday"
            "#,
        )
        .unwrap();
        assert_eq!(
            crate::date_expr::parse_date_expr_with_aliases("yh", reference(), &aliases).unwrap(),
            midnight(reference() - chrono::Duration::days(1))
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

        let aliases = load_from_file(file.path()).unwrap();
        assert_eq!(
            crate::date_expr::parse_date_expr_with_aliases("2moro", reference(), &aliases)
                .unwrap(),
            midnight(reference() + chrono::Duration::days(1))
        );
    }

    #[test]
    fn load_from_file_missing_path_is_an_error() {
        let err = load_from_file(Path::new("/nonexistent/does-not-exist.toml")).unwrap_err();
        assert!(matches!(err, ConfigError::Io(_)));
    }
}
