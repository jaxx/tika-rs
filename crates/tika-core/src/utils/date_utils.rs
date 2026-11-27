// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.utils.DateUtils`.
//!
//! Java's `Date` and `Calendar` arguments are both an [`Instant`] here: the
//! formatters only ever use the calendar's instant, never its zone.

use std::sync::LazyLock;

use super::tika_dates;
use crate::java::time::{Instant, ZoneOffset};

/// The UTC time zone.
pub const UTC: ZoneOffset = ZoneOffset::UTC;

/// Zone used to interpret date values without a time component so they most
/// likely fall within the same day wherever they are later read: `GMT-12:00`.
pub static MIDDAY: LazyLock<ZoneOffset> =
    LazyLock::new(|| ZoneOffset::of_hours(-12).expect("valid offset"));

/// ISO 8601 representation in UTC, truncated to seconds (`Instant.toString`
/// form, e.g. `1970-01-01T00:00:01Z`). Java `formatDate(Date)` and
/// `formatDate(Calendar)`.
pub fn format_date(date: Instant) -> String {
    date.truncated_to_seconds().to_string()
}

/// [`format_date`] without the trailing `Z`. Java builds a calendar in the
/// JVM default zone first, but formats its UTC instant, so the zone never
/// matters.
pub fn format_date_unknown_timezone(date: Instant) -> String {
    let mut s = format_date(date);
    s.pop();
    s
}

/// Delegates to [`tika_dates`]: full-precision dates only. (An instance
/// method in Java.)
pub fn try_to_parse<'a>(date: impl Into<Option<&'a str>>) -> Option<Instant> {
    tika_dates::parse(date)
        .filter(tika_dates::ParsedDate::is_full_precision)
        .map(|d| d.to_instant())
}
