//! Time zones: recognizing a zone written after a time of day, and
//! converting between a zone's wall-clock time and a UTC instant.
//!
//! A zone can be written three ways:
//!
//! - An abbreviation (`PST`, `ET`, `JST`). Abbreviations map to an IANA
//!   region, not a fixed offset, so they follow daylight saving: `PST`,
//!   `PDT` and `PT` all mean `America/Los_Angeles` on the given date. The
//!   built-in table is US-first (`CST` is US Central) and callers can
//!   extend or override it ([`ZoneTable::insert`]).
//! - An IANA name (`America/Los_Angeles`, `asia/tokyo`), matched
//!   case-insensitively.
//! - A raw UTC offset (`UTC`, `UTC-8`, `GMT+5:30`, `UTC+0545`). Raw
//!   offsets are fixed and never follow daylight saving.

use chrono::{DateTime, FixedOffset, LocalResult, NaiveDateTime, Offset, TimeZone, Utc};
use chrono_tz::Tz;
use std::collections::HashMap;
use std::fmt;

/// A time zone as the user wrote it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Zone {
    /// An IANA region, written as an abbreviation or an IANA name.
    Region {
        /// The region the zone resolves to.
        tz: Tz,
        /// What the user wrote, normalized (abbreviations uppercased,
        /// IANA names in their canonical case).
        label: String,
    },
    /// A fixed UTC offset, written as `UTC`, `UTC-8`, `GMT+5:30`, ...
    Fixed {
        /// The offset east of UTC.
        offset: FixedOffset,
        /// What the user wrote, uppercased.
        label: String,
    },
}

/// The wall-clock time doesn't exist in the zone, because a daylight
/// saving change skips over it (e.g. 2:30 AM on a spring-forward day).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NonexistentLocalTime {
    pub local: NaiveDateTime,
    pub zone: String,
}

impl fmt::Display for NonexistentLocalTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} does not exist in {} (skipped by a daylight saving change)",
            self.local.format("%Y-%m-%d %H:%M"),
            self.zone
        )
    }
}

impl std::error::Error for NonexistentLocalTime {}

impl Zone {
    /// A zone for an IANA region, labelled with its canonical name.
    pub fn region(tz: Tz) -> Zone {
        Zone::Region {
            tz,
            label: tz.name().to_string(),
        }
    }

    /// What the user wrote, normalized. Feeding it back through
    /// [`ZoneTable::parse`] gives the same zone.
    pub fn label(&self) -> &str {
        match self {
            Zone::Region { label, .. } | Zone::Fixed { label, .. } => label,
        }
    }

    /// The UTC instant of `local` wall-clock time in this zone. When a
    /// daylight saving change repeats an hour, the earlier instant wins.
    pub fn to_utc(&self, local: NaiveDateTime) -> Result<DateTime<Utc>, NonexistentLocalTime> {
        let resolved = match self {
            Zone::Region { tz, .. } => earliest(tz.from_local_datetime(&local)),
            Zone::Fixed { offset, .. } => earliest(offset.from_local_datetime(&local)),
        };
        resolved.ok_or_else(|| NonexistentLocalTime {
            local,
            zone: self.label().to_string(),
        })
    }

    /// The wall-clock time in this zone at `instant`.
    pub fn from_utc(&self, instant: DateTime<Utc>) -> NaiveDateTime {
        match self {
            Zone::Region { tz, .. } => instant.with_timezone(tz).naive_local(),
            Zone::Fixed { offset, .. } => instant.with_timezone(offset).naive_local(),
        }
    }

    /// The zone's display abbreviation at `instant`: the abbreviation in
    /// effect then for a region (`PDT` in July even if `PST` was written),
    /// or the label for a fixed offset (`UTC-8`).
    pub fn abbreviation_at(&self, instant: DateTime<Utc>) -> String {
        match self {
            Zone::Region { tz, .. } => instant.with_timezone(tz).format("%Z").to_string(),
            Zone::Fixed { label, .. } => label.clone(),
        }
    }
}

fn earliest<T: TimeZone>(result: LocalResult<DateTime<T>>) -> Option<DateTime<Utc>> {
    match result {
        LocalResult::Single(dt) => Some(dt.with_timezone(&Utc)),
        LocalResult::Ambiguous(first, _) => Some(first.with_timezone(&Utc)),
        LocalResult::None => None,
    }
}

/// The UTC instant for `local` wall-clock time in `tz`, never failing: a
/// time skipped by a daylight saving change moves forward by the size of
/// the gap (2:30 AM on a spring-forward day becomes 3:30 AM), the way
/// alarm clocks behave. A repeated hour resolves to the earlier instant.
pub fn local_to_utc_lenient(tz: Tz, local: NaiveDateTime) -> DateTime<Utc> {
    if let Some(instant) = earliest(tz.from_local_datetime(&local)) {
        return instant;
    }
    // Inside a gap: read the wall-clock time with the offset in effect
    // just before the gap. EST 2:30 AM is 7:30 UTC, which is 3:30 AM EDT.
    let day_before = local - chrono::Duration::hours(24);
    let offset = tz
        .from_local_datetime(&day_before)
        .earliest()
        .expect("a day earlier is outside any gap")
        .offset()
        .fix();
    (local - chrono::Duration::seconds(offset.local_minus_utc().into())).and_utc()
}

/// Abbreviation → IANA region lookup, US-first, extendable by callers.
#[derive(Clone, Debug)]
pub struct ZoneTable(HashMap<String, Tz>);

const BUILT_IN_ABBREVIATIONS: &[(&str, Tz)] = &[
    ("est", Tz::America__New_York),
    ("edt", Tz::America__New_York),
    ("et", Tz::America__New_York),
    ("cst", Tz::America__Chicago),
    ("cdt", Tz::America__Chicago),
    ("ct", Tz::America__Chicago),
    ("mst", Tz::America__Denver),
    ("mdt", Tz::America__Denver),
    ("mt", Tz::America__Denver),
    ("pst", Tz::America__Los_Angeles),
    ("pdt", Tz::America__Los_Angeles),
    ("pt", Tz::America__Los_Angeles),
    ("akst", Tz::America__Anchorage),
    ("akdt", Tz::America__Anchorage),
    ("hst", Tz::Pacific__Honolulu),
    ("bst", Tz::Europe__London),
    ("cet", Tz::Europe__Paris),
    ("cest", Tz::Europe__Paris),
    ("eet", Tz::Europe__Athens),
    ("eest", Tz::Europe__Athens),
    ("ist", Tz::Asia__Kolkata),
    ("jst", Tz::Asia__Tokyo),
    ("kst", Tz::Asia__Seoul),
    ("hkt", Tz::Asia__Hong_Kong),
    ("sgt", Tz::Asia__Singapore),
    ("aest", Tz::Australia__Sydney),
    ("aedt", Tz::Australia__Sydney),
    ("nzst", Tz::Pacific__Auckland),
    ("nzdt", Tz::Pacific__Auckland),
];

impl Default for ZoneTable {
    fn default() -> Self {
        ZoneTable(
            BUILT_IN_ABBREVIATIONS
                .iter()
                .map(|(abbr, tz)| (abbr.to_string(), *tz))
                .collect(),
        )
    }
}

impl ZoneTable {
    /// Adds an abbreviation, or repoints a built-in one.
    pub fn insert(&mut self, abbreviation: &str, tz: Tz) {
        self.0.insert(abbreviation.to_lowercase(), tz);
    }

    /// Parses an IANA name, for config values.
    pub fn parse_iana(name: &str) -> Option<Tz> {
        Tz::from_str_insensitive(name).ok()
    }

    /// Reads one whitespace-free word as a zone, or `None` if it isn't one.
    pub fn parse(&self, word: &str) -> Option<Zone> {
        let lower = word.to_lowercase();
        if let Some(offset) = parse_utc_offset(&lower) {
            return Some(Zone::Fixed {
                offset,
                label: word.to_uppercase(),
            });
        }
        if let Some(tz) = self.0.get(&lower) {
            return Some(Zone::Region {
                tz: *tz,
                label: word.to_uppercase(),
            });
        }
        if lower.contains('/') {
            return Self::parse_iana(word).map(Zone::region);
        }
        None
    }
}

/// `utc`, `gmt`, `utc-8`, `utc+05:30`, `gmt+0545`, `utc+14` → offset.
fn parse_utc_offset(lower: &str) -> Option<FixedOffset> {
    let rest = lower
        .strip_prefix("utc")
        .or_else(|| lower.strip_prefix("gmt"))?;
    if rest.is_empty() {
        return FixedOffset::east_opt(0);
    }
    let (sign, digits) = match rest.as_bytes()[0] {
        b'+' => (1, &rest[1..]),
        b'-' => (-1, &rest[1..]),
        _ => return None,
    };
    let (hours, minutes) = match digits.split_once(':') {
        Some((h, m)) => (h, m),
        None if digits.len() > 2 => digits.split_at(digits.len() - 2),
        None => (digits, "0"),
    };
    if hours.is_empty()
        || hours.len() > 2
        || !hours.bytes().all(|b| b.is_ascii_digit())
        || !minutes.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let hours: i32 = hours.parse().ok()?;
    let minutes: i32 = minutes.parse().ok()?;
    if hours > 14 || minutes > 59 {
        return None;
    }
    FixedOffset::east_opt(sign * (hours * 3600 + minutes * 60))
}

/// Whether `word` (as typed) looks like an attempt at a zone that
/// [`ZoneTable::parse`] didn't recognize: an all-caps 2-5 letter word
/// (`XST`) or a letters-and-slash IANA-style name (`America/Nowhere`).
/// Used to report an unknown zone as such, never as a guess.
pub fn looks_like_zone(word: &str) -> bool {
    let caps = (2..=5).contains(&word.len()) && word.bytes().all(|b| b.is_ascii_uppercase());
    let iana = word.contains('/')
        && word
            .bytes()
            .all(|b| b.is_ascii_alphabetic() || b == b'/' || b == b'_' || b == b'-');
    caps || iana
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn local(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, d)
            .unwrap()
            .and_hms_opt(h, min, 0)
            .unwrap()
    }

    fn utc(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<Utc> {
        local(y, m, d, h, min).and_utc()
    }

    #[test]
    fn abbreviations_follow_daylight_saving() {
        let table = ZoneTable::default();
        // July: Los Angeles is on PDT (UTC-7), whichever abbreviation is written.
        for word in ["PST", "PDT", "PT", "pst"] {
            let zone = table.parse(word).unwrap();
            assert_eq!(
                zone.to_utc(local(2026, 7, 8, 21, 0)).unwrap(),
                utc(2026, 7, 9, 4, 0),
                "{word}"
            );
        }
        // January: PST (UTC-8).
        let zone = table.parse("PDT").unwrap();
        assert_eq!(
            zone.to_utc(local(2026, 1, 8, 21, 0)).unwrap(),
            utc(2026, 1, 9, 5, 0)
        );
    }

    #[test]
    fn ambiguous_abbreviations_resolve_us_first_and_can_be_overridden() {
        let mut table = ZoneTable::default();
        assert_eq!(
            table.parse("CST").unwrap(),
            Zone::Region {
                tz: Tz::America__Chicago,
                label: "CST".into()
            }
        );
        table.insert("CST", Tz::Asia__Shanghai);
        assert_eq!(
            table
                .parse("cst")
                .unwrap()
                .to_utc(local(2026, 7, 8, 9, 0))
                .unwrap(),
            utc(2026, 7, 8, 1, 0)
        );
    }

    #[test]
    fn iana_names_match_case_insensitively() {
        let zone = ZoneTable::default().parse("asia/tokyo").unwrap();
        assert_eq!(zone.label(), "Asia/Tokyo");
        assert_eq!(
            zone.to_utc(local(2026, 7, 8, 9, 0)).unwrap(),
            utc(2026, 7, 8, 0, 0)
        );
    }

    #[test]
    fn raw_offsets_are_fixed() {
        let table = ZoneTable::default();
        let cases = [
            ("UTC", utc(2026, 7, 8, 21, 0)),
            ("GMT", utc(2026, 7, 8, 21, 0)),
            ("UTC-8", utc(2026, 7, 9, 5, 0)),
            ("utc+5:30", utc(2026, 7, 8, 15, 30)),
            ("GMT+0545", utc(2026, 7, 8, 15, 15)),
        ];
        for (word, expected) in cases {
            let zone = table.parse(word).unwrap();
            assert_eq!(
                zone.to_utc(local(2026, 7, 8, 21, 0)).unwrap(),
                expected,
                "{word}"
            );
        }
        assert!(table.parse("UTC+15").is_none());
        assert!(table.parse("UTC8").is_none());
    }

    #[test]
    fn unknown_words_are_not_zones() {
        let table = ZoneTable::default();
        for word in ["XST", "today", "12/10", "America/Nowhere", "tue"] {
            assert!(table.parse(word).is_none(), "{word}");
        }
        assert!(looks_like_zone("XST"));
        assert!(looks_like_zone("America/Nowhere"));
        assert!(!looks_like_zone("xst"));
        assert!(!looks_like_zone("12/10"));
    }

    #[test]
    fn spring_forward_gap_is_an_error_and_fall_back_takes_the_earlier_hour() {
        let ny = ZoneTable::default().parse("ET").unwrap();
        assert!(ny.to_utc(local(2026, 3, 8, 2, 30)).is_err());
        // Nov 1 2026, 1:30 AM happens twice; the EDT (UTC-4) one is first.
        assert_eq!(
            ny.to_utc(local(2026, 11, 1, 1, 30)).unwrap(),
            utc(2026, 11, 1, 5, 30)
        );
    }

    #[test]
    fn lenient_conversion_moves_gap_times_forward() {
        assert_eq!(
            local_to_utc_lenient(Tz::America__New_York, local(2026, 3, 8, 2, 30)),
            // 3:30 AM EDT
            utc(2026, 3, 8, 7, 30)
        );
        assert_eq!(
            local_to_utc_lenient(Tz::America__New_York, local(2026, 3, 8, 9, 0)),
            utc(2026, 3, 8, 13, 0)
        );
    }

    #[test]
    fn abbreviation_shown_is_the_one_in_effect() {
        let zone = ZoneTable::default().parse("PST").unwrap();
        assert_eq!(zone.abbreviation_at(utc(2026, 7, 9, 4, 0)), "PDT");
        assert_eq!(zone.abbreviation_at(utc(2026, 1, 9, 4, 0)), "PST");
        let fixed = ZoneTable::default().parse("utc-8").unwrap();
        assert_eq!(fixed.abbreviation_at(utc(2026, 1, 9, 4, 0)), "UTC-8");
    }
}
