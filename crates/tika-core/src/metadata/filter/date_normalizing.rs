// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.filter.DateNormalizingMetadataFilter`.

use super::{MetadataFilterBase, base_filter};
use crate::error::TikaError;
use crate::java::time::Instant;
use crate::metadata::{Metadata, Property, ValueType};
use crate::utils::tika_dates;

/// Java `DateNormalizingMetadataFilter.Config`.
#[derive(Debug, Clone)]
pub struct DateNormalizingMetadataFilterConfig {
    pub default_time_zone: String,
}

impl Default for DateNormalizingMetadataFilterConfig {
    fn default() -> Self {
        DateNormalizingMetadataFilterConfig {
            default_time_zone: "UTC".into(),
        }
    }
}

/// A fixed time zone: Java's `TimeZone.getTimeZone(ZoneId.of(id))`, as its
/// `toZoneId()` id, and its offset from UTC in seconds.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FixedZone {
    id: String,
    offset_seconds: i32,
}

fn zone_error(message: String) -> TikaError {
    TikaError::config(message)
}

/// Java `ZoneOffset.of(id)`: `Z`, `±h`, `±hh`, `±hhmm`, `±hh:mm`,
/// `±hhmmss`, `±hh:mm:ss`; within ±18:00. The seconds, or the error.
fn zone_offset_of(id: &str) -> Result<i32, String> {
    if id == "Z" {
        return Ok(0);
    }
    let b = id.as_bytes();
    let invalid = || format!("Invalid ID for ZoneOffset, invalid format: {id}");
    // Java's `+h` is `+0h`
    let padded;
    let b: &[u8] = if b.len() == 2 {
        padded = [b[0], b'0', b[1]];
        &padded
    } else {
        b
    };
    let number = |pos: usize, colon: bool| -> Result<i32, String> {
        if colon && b[pos - 1] != b':' {
            return Err(format!(
                "Invalid ID for ZoneOffset, colon not found when expected: {id}"
            ));
        }
        let (c1, c2) = (b[pos], b[pos + 1]);
        if !c1.is_ascii_digit() || !c2.is_ascii_digit() {
            return Err(format!(
                "Invalid ID for ZoneOffset, non numeric characters found: {id}"
            ));
        }
        Ok(i32::from(c1 - b'0') * 10 + i32::from(c2 - b'0'))
    };
    let (h, m, s) = match b.len() {
        3 => (number(1, false)?, 0, 0),
        5 => (number(1, false)?, number(3, false)?, 0),
        6 => (number(1, false)?, number(4, true)?, 0),
        7 => (number(1, false)?, number(3, false)?, number(5, false)?),
        9 => (number(1, false)?, number(4, true)?, number(7, true)?),
        _ => return Err(invalid()),
    };
    // Java checks the sign after the digits
    let negative = match b[0] {
        b'+' => false,
        b'-' => true,
        _ => {
            return Err(format!(
                "Invalid ID for ZoneOffset, plus/minus not found when expected: {id}"
            ));
        }
    };
    // ZoneOffset.ofHoursMinutesSeconds on the positive parts
    if h > 18 {
        return Err(format!(
            "Zone offset hours not in valid range: value {} is not in the range -18 to 18",
            if negative { -h } else { h }
        ));
    }
    if m > 59 {
        return Err(format!(
            "Zone offset minutes not in valid range: value {} is not in the range -59 to 59",
            if negative { -m } else { m }
        ));
    }
    if s > 59 {
        return Err(format!(
            "Zone offset seconds not in valid range: value {} is not in the range -59 to 59",
            if negative { -s } else { s }
        ));
    }
    if h == 18 && (m != 0 || s != 0) {
        return Err("Zone offset not in valid range: -18:00 to +18:00".into());
    }
    let total = h * 3600 + m * 60 + s;
    Ok(if negative { -total } else { total })
}

/// Java `ZoneOffset.getId()`: `Z`, `+01:00`, `-05:30`, `+01:00:30`.
fn offset_id(total: i32) -> String {
    if total == 0 {
        return "Z".into();
    }
    let sign = if total < 0 { '-' } else { '+' };
    let a = total.abs();
    let (h, m, s) = (a / 3600, a / 60 % 60, a % 60);
    if s == 0 {
        format!("{sign}{h:02}:{m:02}")
    } else {
        format!("{sign}{h:02}:{m:02}:{s:02}")
    }
}

/// The `Etc/` zones with fixed rules, and their UTC aliases (tzdb).
const UTC_REGIONS: [&str; 14] = [
    "Etc/UTC",
    "Etc/UCT",
    "Etc/Universal",
    "Etc/Zulu",
    "Etc/GMT",
    "Etc/GMT0",
    "Etc/GMT+0",
    "Etc/GMT-0",
    "Etc/Greenwich",
    "UCT",
    "Universal",
    "Zulu",
    "Greenwich",
    "GMT0",
];

/// A region id: Java's format check, then the fixed regions tika-rs knows
/// (it has no time-zone database).
fn region(id: &str) -> Result<FixedZone, String> {
    let b = id.as_bytes();
    let well_formed = b.len() >= 2
        && b[0].is_ascii_alphabetic()
        && b[1..]
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || b"~/._+-".contains(c));
    if !well_formed {
        return Err(format!(
            "Invalid ID for region-based ZoneId, invalid format: {id}"
        ));
    }
    if UTC_REGIONS.contains(&id) {
        return Ok(FixedZone {
            id: id.into(),
            offset_seconds: 0,
        });
    }
    // Etc/GMT+N is N hours *behind* UTC (POSIX sign); tzdb has -14..=+12
    if let Some(rest) = id.strip_prefix("Etc/GMT")
        && let Some((sign, n)) = rest.split_at_checked(1)
        && (sign == "+" || sign == "-")
        && !n.is_empty()
        && !n.starts_with('0')
        && n.bytes().all(|c| c.is_ascii_digit())
        && let Ok(n) = n.parse::<i32>()
        && ((sign == "+" && n <= 12) || (sign == "-" && n <= 14))
    {
        let hours = if sign == "+" { -n } else { n };
        return Ok(FixedZone {
            id: id.into(),
            offset_seconds: hours * 3600,
        });
    }
    Err(format!(
        "Unknown time-zone ID: {id} (tika-rs has no time-zone database: use UTC, \
         an offset such as +02:00, or a fixed Etc/ zone)"
    ))
}

/// Java `TimeZone.getTimeZone(ZoneId.of(id))`: offset ids become `GMT…`
/// (`Z` and a zero offset `UTC`), `UT` is `GMT`, and a prefixed zero
/// offset is its prefix.
fn zone_of(id: &str) -> Result<FixedZone, TikaError> {
    let offset = |prefix: &str, total: i32| FixedZone {
        id: if total == 0 {
            match prefix {
                "" | "UTC" => "UTC".to_string(),
                _ => "GMT".to_string(),
            }
        } else {
            format!("GMT{}", offset_id(total))
        },
        offset_seconds: total,
    };
    if id.len() <= 1 || id.starts_with('+') || id.starts_with('-') {
        return zone_offset_of(id)
            .map(|t| offset("", t))
            .map_err(zone_error);
    }
    let prefix_len = if id.starts_with("UTC") || id.starts_with("GMT") {
        3
    } else if id.starts_with("UT") {
        2
    } else {
        return region(id).map_err(zone_error);
    };
    let (prefix, rest) = id.split_at(prefix_len);
    if rest.is_empty() {
        return Ok(offset(prefix, 0));
    }
    if !rest.starts_with('+') && !rest.starts_with('-') {
        return region(id).map_err(zone_error);
    }
    zone_offset_of(rest)
        .map(|t| offset(prefix, t))
        .map_err(|_| zone_error(format!("Invalid ID for offset-based ZoneId: {id}")))
}

/// Rewrites every value of every DATE property to canonical UTC
/// (`yyyy-MM-dd'T'HH:mm:ss'Z'`). An explicit offset is honoured; zone-less
/// values are read in the default time zone (UTC unless set), date-only
/// and partial values at midday on their first day there (`TikaDates`).
/// Unparseable values are left as they are, with a warning logged.
///
/// The default time zone may be `UTC`, `GMT`, `UT`, `Z`, a fixed offset
/// (`+02:00`, `UTC-05:30`, ...) or a fixed `Etc/` zone; a region with
/// daylight-saving rules (`Europe/Tallinn`) is refused, as tika-rs has no
/// time-zone database.
#[derive(Debug, Clone)]
pub struct DateNormalizingMetadataFilter {
    default_time_zone: FixedZone,
}

impl Default for DateNormalizingMetadataFilter {
    fn default() -> Self {
        DateNormalizingMetadataFilter {
            default_time_zone: FixedZone {
                id: "UTC".into(),
                offset_seconds: 0,
            },
        }
    }
}

impl DateNormalizingMetadataFilter {
    pub fn new() -> Self {
        Self::default()
    }

    /// `DateNormalizingMetadataFilter(Config)`. Fails as Java's
    /// `ZoneId.of` does (unchecked there).
    pub fn from_config(config: DateNormalizingMetadataFilterConfig) -> Result<Self, TikaError> {
        Ok(DateNormalizingMetadataFilter {
            default_time_zone: zone_of(&config.default_time_zone)?,
        })
    }

    /// `setDefaultTimeZone`: fails as Java's `ZoneId.of`.
    pub fn set_default_time_zone(&mut self, time_zone_id: &str) -> Result<(), TikaError> {
        self.default_time_zone = zone_of(time_zone_id)?;
        Ok(())
    }

    /// `getDefaultTimeZone`: the normalised id (`+02:00` is `GMT+02:00`).
    pub fn get_default_time_zone(&self) -> &str {
        &self.default_time_zone.id
    }

    /// Canonical UTC, or `None` to leave the value as it is.
    fn to_utc(&self, value: &str) -> Option<String> {
        let Some(d) = tika_dates::parse(value) else {
            log::warn!("Couldn't convert date to UTC: >{}<", abbreviate(value));
            return None;
        };
        let offset = d
            .offset()
            .map_or(self.default_time_zone.offset_seconds, |o| o.total_seconds());
        let local = d
            .local_date_time()
            .to_epoch_second(crate::java::time::ZoneOffset::UTC);
        let Some(instant) = Instant::of_epoch_second(local - i64::from(offset)) else {
            log::warn!("Couldn't convert date to UTC: >{}<", abbreviate(value));
            return None;
        };
        let u = instant.utc_date_time();
        Some(format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
            u.year(),
            u.month(),
            u.day(),
            u.hour(),
            u.minute(),
            u.second()
        ))
    }
}

fn abbreviate(value: &str) -> String {
    // Java counts UTF-16 units
    let units: Vec<u16> = value.encode_utf16().collect();
    if units.len() > 100 {
        format!("{}...", String::from_utf16_lossy(&units[..100]))
    } else {
        value.to_string()
    }
}

impl MetadataFilterBase for DateNormalizingMetadataFilter {
    fn filter_metadata(&self, metadata: &mut Metadata) {
        let names: Vec<String> = metadata.names().map(str::to_string).collect();
        for n in &names {
            let Some(property) = Property::get(n) else {
                continue;
            };
            if property.value_type() != ValueType::Date {
                continue;
            }
            let values: Vec<String> = metadata
                .get_values(&property)
                .iter()
                .map(|v| self.to_utc(v).unwrap_or_else(|| v.clone()))
                .collect();
            metadata.set_values(&property, &values);
        }
    }
}

base_filter!(
    DateNormalizingMetadataFilter,
    "org.apache.tika.metadata.filter.DateNormalizingMetadataFilter"
);
