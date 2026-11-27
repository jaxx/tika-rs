// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.utils.TikaDates`: the one parser for date
//! strings from documents.
//!
//! Each value is routed by its leading shape to a family (ISO 8601 / W3C-DTF,
//! PDF `D:`, EXIF, RFC 5322 and other month-name forms, ctime, slash dates,
//! 8/12/14-digit strings) and must match that family whole; there is no
//! prefix matching.
//!
//! Rules: years outside [`MIN_YEAR`]..[`MAX_YEAR`] and offsets outside
//! -12:00..+14:00 are rejected; the calendar is proleptic Gregorian as
//! written; slash dates are month-first unless the first field is over 12
//! (day-first) or over 31 (yy/M/d); two-digit years 00-49 are 20xx (RFC
//! 5322); named zones are fixed offsets (EDT is -4 all year) and an unknown
//! 2-5 letter name means the zone is unknown (RFC 5322 4.3); a date-only
//! value has no zone even if one was written.
//!
//! Producer quirks accepted: `HH:mmss`, `HH.mm.ss`, one-digit seconds,
//! trailing `:cc` after seconds, `Z00:00`, apostrophes in offsets
//! (`-06'00'`), AM/PM after an ISO time, `D:` followed by ISO, a trailing
//! `(comment)`, a missing sign on a `0000` offset, and, in mail forms only,
//! junk after a complete time and numeric offset. Inputs over
//! [`MAX_LENGTH`] UTF-16 units are rejected unread.
//!
//! Storage ([`ParsedDate::to_metadata_string`]): explicit zone → canonical
//! UTC `...Z`; no zone → `yyyy-MM-dd'T'HH:mm:ss`; date-only → `yyyy-MM-dd`.
//! Reading back ([`ParsedDate::to_instant`]) treats no zone as UTC and
//! date-only as midday UTC.
//!
//! Regex translation (Java → `regex` crate): `\d` → `[0-9]` and `\s` →
//! [`ws!`] because Java's are ASCII-only; a Java `$` also matches before a
//! final line terminator, emulated by an optional `eol` group that the
//! replacements put back. The ISO pattern's backreference / lookbehind is a
//! post-match check (see [`iso`]), the mail-noise lookahead a negated class.

use std::fmt;
use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::java::time::{DateTimeError, Instant, LocalDateTime, ZoneOffset, month_name};
use crate::java::{java_len, java_trim};

pub const MIN_YEAR: i32 = 1000;
pub const MAX_YEAR: i32 = 2200;
/// Real dates, mail comments included, are far shorter; bounds regex work on
/// hostile input.
pub const MAX_LENGTH: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Precision {
    Year,
    Month,
    Day,
    Minute,
    Second,
}

/// Java enum `toString`: `YEAR`, `MONTH`, ...
impl fmt::Display for Precision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Precision::Year => "YEAR",
            Precision::Month => "MONTH",
            Precision::Day => "DAY",
            Precision::Minute => "MINUTE",
            Precision::Second => "SECOND",
        })
    }
}

/// A parsed date. The offset is `None` when the source had none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParsedDate {
    local: LocalDateTime,
    offset: Option<ZoneOffset>,
    precision: Precision,
}

impl ParsedDate {
    pub fn local_date_time(&self) -> LocalDateTime {
        self.local
    }
    pub fn offset(&self) -> Option<ZoneOffset> {
        self.offset
    }
    pub fn has_zone(&self) -> bool {
        self.offset.is_some()
    }
    pub fn precision(&self) -> Precision {
        self.precision
    }

    /// Day precision or finer.
    pub fn is_full_precision(&self) -> bool {
        self.precision >= Precision::Day
    }

    /// Zone-less values read as UTC.
    pub fn to_instant(&self) -> Instant {
        self.local
            .to_instant(self.offset.unwrap_or(ZoneOffset::UTC))
    }

    /// Canonical `yyyy-MM-dd'T'HH:mm:ss'Z'`, truncated to seconds.
    pub fn to_canonical_string(&self) -> String {
        let u = self.to_instant().truncated_to_seconds().utc_date_time();
        format!("{}Z", zoneless(&u))
    }

    /// Stored form: `yyyy-MM-dd` if date-only, else `...Z` if zoned, else
    /// `yyyy-MM-dd'T'HH:mm:ss`.
    pub fn to_metadata_string(&self) -> String {
        if self.precision == Precision::Day {
            return date_only(&self.local);
        }
        if self.offset.is_some() {
            return self.to_canonical_string();
        }
        zoneless(&self.local)
    }
}

/// Java `local + offset + " (" + precision + ")"`.
impl fmt::Display for ParsedDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.local)?;
        if let Some(o) = self.offset {
            write!(f, "{o}")?;
        }
        write!(f, " ({})", self.precision)
    }
}

// Pattern `yyyy` is year-of-era padded to 4; parse() keeps years in
// 1000..=2200 so plain `{:04}` is the same.
fn date_only(l: &LocalDateTime) -> String {
    format!("{:04}-{:02}-{:02}", l.year(), l.month(), l.day())
}

fn zoneless(l: &LocalDateTime) -> String {
    format!(
        "{}T{:02}:{:02}:{:02}",
        date_only(l),
        l.hour(),
        l.minute(),
        l.second()
    )
}

// ---- patterns ----

/// Java `\s`: ASCII whitespace only.
macro_rules! ws {
    () => {
        r"[ \t\n\x0B\x0C\r]"
    };
}
/// Java `$` (no MULTILINE): end of input, or before a final line terminator
/// (only the ones whitespace collapsing leaves behind can occur here).
macro_rules! eol {
    () => {
        r"(?P<eol>[\x{85}\x{2028}\x{2029}])?$"
    };
}
/// Java `.`: any char but a line terminator.
macro_rules! dot {
    () => {
        r"[^\n\r\x{85}\x{2028}\x{2029}]"
    };
}
macro_rules! offset {
    () => {
        r"(?:(?:GMT|UTC)?([+-])([0-9]{1,2})(?::?([0-9]{2}))?)"
    };
}
macro_rules! zone {
    () => {
        concat!("(?:", ws!(), "*(?:", offset!(), "|(Z|[A-Z]{1,5})))?")
    };
}
macro_rules! time {
    () => {
        concat!(
            r"([0-9]{1,2}):([0-9]{1,2})(?::([0-9]{1,2})(?:[.,][0-9]{1,9})?)?(?:",
            ws!(),
            r"*([AP])\.?M\.?)?"
        )
    };
}

fn re(p: &str) -> Regex {
    Regex::new(p).expect("valid date pattern")
}

// Java: (\d{4})(?:-(\d{1,2})(?:-(\d{1,2})(?:(?:T|\s+)(\d{1,2})([:.])(\d{2})
//   (?:(?:\5|(?<=:\d\d))(\d{1,2})(?::\d{2})?(?:[.,]\d{1,9})?)?(?:\s*([AP])\.?M\.?)?)?)?)? ZONE
// The seconds separator `(?:\5|(?<=:\d\d))` becomes group 7 `([:.]?)`, checked
// in iso(); later groups shift by one (seconds 8, AM/PM 9, zone 10).
static ISO: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^([0-9]{4})(?:-([0-9]{1,2})(?:-([0-9]{1,2})(?:(?:T|",
        ws!(),
        r"+)([0-9]{1,2})([:.])([0-9]{2})(?:([:.]?)([0-9]{1,2})(?::[0-9]{2})?(?:[.,][0-9]{1,9})?)?",
        r"(?:",
        ws!(),
        r"*([AP])\.?M\.?)?)?)?)?",
        zone!(),
        "$"
    ))
});
static PDF: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(D:)?",
        ws!(),
        r"*([0-9]{4})([0-9]{2})?([0-9]{2})?([0-9]{2})?([0-9]{2})?([0-9]{2})?",
        r"(?:(Z)(?:00'?00'?|')?|([+-])([0-9]{1,2})(?:'?([0-9]{2})'{0,2})?)?$"
    ))
});
static EXIF: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^([0-9]{4}):([0-9]{2}):([0-9]{2})",
        r"(?:[ T]([0-9]{2}):([0-9]{2})(?::([0-9]{2})(?:\.[0-9]{1,9})?)?)?",
        zone!(),
        "$"
    ))
});
/// d MMM yyyy [time] [zone]
static DAY_MONTH: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^([0-9]{1,2})[ -]([A-Z]{3,9})\.?,?[ -]([0-9]{4}|[0-9]{2})(?:,?",
        ws!(),
        "+",
        time!(),
        ")?",
        zone!(),
        "$"
    ))
});
/// MMM d[,] yyyy [time] [zone]
static MONTH_DAY: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^([A-Z]{3,9})\.?",
        ws!(),
        r"+([0-9]{1,2})(?:ST|ND|RD|TH)?,?",
        ws!(),
        r"+([0-9]{4})(?:,?",
        ws!(),
        "+",
        time!(),
        ")?",
        zone!(),
        "$"
    ))
});
/// ctime: MMM d HH:mm:ss [zone-name] yyyy [offset]
static CTIME: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^([A-Z]{3,9})",
        ws!(),
        r"+([0-9]{1,2})",
        ws!(),
        "+",
        time!(),
        "(?:",
        ws!(),
        r"+([A-Z]{1,5}))?",
        ws!(),
        r"+([0-9]{4})",
        zone!(),
        "$"
    ))
});
/// M/d/yy[yy] or d/M/yy[yy] [time] [zone]
static SLASH: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^([0-9]{1,2})/([0-9]{1,2})/([0-9]{4}|[0-9]{1,2})(?:,?",
        ws!(),
        "+",
        time!(),
        ")?",
        zone!(),
        "$"
    ))
});
static SLASH_YMD: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^([0-9]{4})/([0-9]{1,2})/([0-9]{1,2})(?:",
        ws!(),
        "+",
        time!(),
        ")?",
        zone!(),
        "$"
    ))
});

static WEEKDAY: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:MON|TUE|TUES|WED|THU|THUR|THURS|FRI|SAT|SUN)(?:DAY|NESDAY|SDAY|RSDAY|URDAY)?\.?,?",
        ws!(),
        "+"
    ))
});
static TRAILING_COMMENT: LazyLock<Regex> =
    LazyLock::new(|| re(concat!(ws!(), r"*\([^()]*\)", eol!())));
static WHITESPACE: LazyLock<Regex> = LazyLock::new(|| re(concat!(ws!(), "+")));
/// Producer quirk: an explicit UTC marker followed by a redundant zero offset.
static Z_ZERO: LazyLock<Regex> = LazyLock::new(|| re("Z00:?00"));
/// "-0400 EDT": a name after an explicit offset is redundant.
static OFFSET_THEN_NAME: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"([+-][0-9]{2}:?[0-9]{2})",
        ws!(),
        r"+[A-Z]{2,5}",
        eol!()
    ))
});
// Java: \d:\d{2}(?::\d{2})?\s*([+-]\d{4})(?![\d:]).+$ — the lookahead plus
// `.+` is a first char that is neither a digit, a colon nor a terminator.
static AFTER_OFFSET: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"[0-9]:[0-9]{2}(?::[0-9]{2})?",
        ws!(),
        r"*([+-][0-9]{4})[^0-9:\n\r\x{85}\x{2028}\x{2029}]",
        dot!(),
        "*",
        eol!()
    ))
});
/// RFC 5322 allows a missing sign only for the zero offset.
static UNSIGNED_ZERO: LazyLock<Regex> = LazyLock::new(|| re(concat!(ws!(), "0000", eol!())));

const ZONE_NAMES: &[(&str, i32)] = &[
    ("Z", 0),
    ("UT", 0),
    ("UTC", 0),
    ("GMT", 0),
    ("EST", -5),
    ("EDT", -4),
    ("CST", -6),
    ("CDT", -5),
    ("MST", -7),
    ("MDT", -6),
    ("PST", -8),
    ("PDT", -7),
    ("CET", 1),
    ("CEST", 2),
    ("MET", 1),
    ("MEST", 2),
    ("WET", 0),
    ("WEST", 1),
    ("EET", 2),
    ("EEST", 3),
    ("MSK", 3),
    ("JST", 9),
    ("HST", -10),
    ("AKST", -9),
    ("AKDT", -8),
    ("NZST", 12),
    ("NZDT", 13),
];

const MONTHS: [&str; 12] = [
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];

// ---- public API ----

/// Parse a document date. `None` input, blank, over-long, unparseable or
/// out-of-bounds values give `None`.
pub fn parse<'a>(raw: impl Into<Option<&'a str>>) -> Option<ParsedDate> {
    let raw = raw.into()?;
    let trimmed = java_trim(raw);
    if java_len(trimmed) > MAX_LENGTH {
        return None;
    }
    // Java toUpperCase(Locale.ROOT): full Unicode case mapping, as here.
    let s = WHITESPACE.replace_all(trimmed, " ").to_uppercase();
    if s.is_empty() {
        return None;
    }
    // Java catches DateTimeException / NumberFormatException → empty.
    route(&s).ok().flatten().filter(in_bounds)
}

/// Canonical UTC string for a full-precision date, else `None`.
pub fn normalize<'a>(raw: impl Into<Option<&'a str>>) -> Option<String> {
    parse(raw)
        .filter(ParsedDate::is_full_precision)
        .map(|d| d.to_canonical_string())
}

/// [`ParsedDate::to_metadata_string`] for a full-precision date, else `None`.
pub fn to_metadata_string<'a>(raw: impl Into<Option<&'a str>>) -> Option<String> {
    parse(raw)
        .filter(ParsedDate::is_full_precision)
        .map(|d| d.to_metadata_string())
}

/// Like [`to_metadata_string`] but keeps `yyyy` / `yyyy-MM`; source-specific
/// keys only.
pub fn to_metadata_string_keep_partial<'a>(raw: impl Into<Option<&'a str>>) -> Option<String> {
    parse(raw).map(|d| {
        let l = d.local_date_time();
        match d.precision() {
            Precision::Year => format!("{:04}", l.year()),
            Precision::Month => format!("{:04}-{:02}", l.year(), l.month()),
            _ => d.to_metadata_string(),
        }
    })
}

/// For dates decoded from binary fields; `None` is out of bounds.
pub fn in_year_bounds(instant: impl Into<Option<Instant>>) -> bool {
    instant
        .into()
        .is_some_and(|i| (MIN_YEAR..=MAX_YEAR).contains(&i.utc_year()))
}

fn in_bounds(d: &ParsedDate) -> bool {
    in_year_bounds(d.to_instant())
}

// ---- routing ----

/// `Err` = Java threw (whole parse fails), `Ok(None)` = this family rejects.
type Parsed = Result<Option<ParsedDate>, DateTimeError>;
/// Zone groups: `None` = reject, `Some(None)` = no/unknown zone.
type Zone = Option<Option<ZoneOffset>>;

// Java tests `Character.isDigit`/`isLetter` and `charAt` (UTF-16 index) on
// the first chars; we test ASCII bytes. They differ only for non-ASCII
// input, which every family regex rejects anyway.
fn route(s: &str) -> Parsed {
    let s = TRAILING_COMMENT.replacen(s, 1, "${eol}");
    let s: &str = &s;
    if s.is_empty() {
        return Ok(None);
    }
    let b = s.as_bytes();
    if let Some(rest) = s.strip_prefix("D:") {
        return if b.len() > 6 && b[6] == b'-' {
            iso(rest)
        } else {
            pdf(s)
        };
    }
    if b[0].is_ascii_digit() {
        if b.len() > 4 && b[1..4].iter().all(u8::is_ascii_digit) {
            return match b[4] {
                b'-' => iso(s),
                b':' => exif(s),
                b'/' => slash_ymd(s),
                c if c.is_ascii_digit() => pdf(s),
                _ => Ok(None),
            };
        }
        if java_len(s) == 4 {
            return iso(s);
        }
        if let Some(i) = s.find('/')
            && i > 0
            && i < 3
        {
            return slash(s);
        }
        return day_month(&strip_mail_noise(s));
    }
    let t = WEEKDAY.replacen(s, 1, "");
    let first_is_letter = s.chars().next().is_some_and(char::is_alphabetic);
    if t.is_empty() || (t == s && !first_is_letter) {
        return Ok(None);
    }
    if t.as_bytes()[0].is_ascii_digit() {
        return route(&t);
    }
    let t = strip_mail_noise(&t);
    match month_day(&t)? {
        Some(d) => Ok(Some(d)),
        None => ctime(&t),
    }
}

fn strip_mail_noise(s: &str) -> String {
    let mut s = s.to_string();
    if let Some(junk) = AFTER_OFFSET.captures(&s) {
        let end = junk.get(1).expect("group 1 participates").end();
        s.truncate(end);
    }
    let s = TRAILING_COMMENT.replacen(&s, 1, "${eol}");
    let s = s.replace(" AT ", " ");
    let s = OFFSET_THEN_NAME.replacen(&s, 1, "${1}${eol}");
    UNSIGNED_ZERO.replacen(&s, 1, " +0000${eol}").into_owned()
}

fn g<'h>(m: &Captures<'h>, i: usize) -> Option<&'h str> {
    m.get(i).map(|x| x.as_str())
}

fn iso(s: &str) -> Parsed {
    // PDF-style offsets in ISO strings: -06'00'
    let s = s.replace('\'', "");
    let s = Z_ZERO.replacen(&s, 1, "Z");
    let Some(m) = ISO.captures(&s) else {
        return Ok(None);
    };
    // Java `(?:\5|(?<=:\d\d))`: the seconds separator repeats the minutes
    // one, or is empty after `HH:mm`. Nothing after the minutes can start
    // with [:.] or a digit, so Java rejects every other separator too.
    if let Some(sep2) = g(&m, 7) {
        let sep = &m[5];
        if !(sep2 == sep || (sep2.is_empty() && sep == ":")) {
            return Ok(None);
        }
    }
    let year = int(&m[1])?;
    let Some(month) = g(&m, 2) else {
        return partial(year, 1, Precision::Year);
    };
    let Some(day) = g(&m, 3) else {
        return partial(year, int(month)?, Precision::Month);
    };
    build(
        year,
        int(month)?,
        int(day)?,
        g(&m, 4),
        g(&m, 6),
        g(&m, 8),
        g(&m, 9),
        zone(&m, 10)?,
    )
}

fn pdf(s: &str) -> Parsed {
    let Some(m) = PDF.captures(s) else {
        return Ok(None);
    };
    let prefixed = m.get(1).is_some();
    let digits = 4 + 2 * (3..=7).take_while(|&i| m.get(i).is_some()).count();
    // bare digits are dates only at 8, 12 or 14 digits
    if !prefixed && digits != 8 && digits != 12 && digits != 14 {
        return Ok(None);
    }
    let year = int(&m[2])?;
    let Some(month) = g(&m, 3) else {
        return partial(year, 1, Precision::Year);
    };
    let Some(day) = g(&m, 4) else {
        return partial(year, int(month)?, Precision::Month);
    };
    if m.get(5).is_some() && m.get(6).is_none() {
        return Ok(None);
    }
    let off = if m.get(8).is_some() {
        Some(ZoneOffset::UTC)
    } else if let Some(sign) = g(&m, 9) {
        Some(offset(sign, &m[10], g(&m, 11))?)
    } else {
        None
    };
    build(
        year,
        int(month)?,
        int(day)?,
        g(&m, 5),
        g(&m, 6),
        g(&m, 7),
        None,
        Some(off),
    )
}

fn exif(s: &str) -> Parsed {
    let Some(m) = EXIF.captures(s) else {
        return Ok(None);
    };
    build(
        int(&m[1])?,
        int(&m[2])?,
        int(&m[3])?,
        g(&m, 4),
        g(&m, 5),
        g(&m, 6),
        None,
        zone(&m, 7)?,
    )
}

fn day_month(s: &str) -> Parsed {
    let Some(m) = DAY_MONTH.captures(s) else {
        return Ok(None);
    };
    let Some(month) = month(&m[2]) else {
        return Ok(None);
    };
    build(
        year(&m[3])?,
        month,
        int(&m[1])?,
        g(&m, 4),
        g(&m, 5),
        g(&m, 6),
        g(&m, 7),
        zone(&m, 8)?,
    )
}

fn month_day(s: &str) -> Parsed {
    let Some(m) = MONTH_DAY.captures(s) else {
        return Ok(None);
    };
    let Some(month) = month(&m[1]) else {
        return Ok(None);
    };
    build(
        int(&m[3])?,
        month,
        int(&m[2])?,
        g(&m, 4),
        g(&m, 5),
        g(&m, 6),
        g(&m, 7),
        zone(&m, 8)?,
    )
}

fn ctime(s: &str) -> Parsed {
    let Some(m) = CTIME.captures(s) else {
        return Ok(None);
    };
    let Some(month) = month(&m[1]) else {
        return Ok(None);
    };
    let Some(mut z) = zone(&m, 9)? else {
        return Ok(None);
    };
    if let Some(name) = g(&m, 7) {
        let Some(named) = named_or_unknown(name) else {
            return Ok(None);
        };
        if z.is_none() {
            z = named;
        } else if named.is_some() && named != z {
            return Ok(None); // a known name contradicting the numeric offset
        }
    }
    build(
        int(&m[8])?,
        month,
        int(&m[2])?,
        g(&m, 3),
        g(&m, 4),
        g(&m, 5),
        g(&m, 6),
        Some(z),
    )
}

fn slash(s: &str) -> Parsed {
    let Some(m) = SLASH.captures(s) else {
        return Ok(None);
    };
    let a = int(&m[1])?;
    let b = int(&m[2])?;
    if a > 31 {
        // only a year can be > 31: yy/M/d
        return build(
            year(&m[1])?,
            b,
            int(&m[3])?,
            g(&m, 4),
            g(&m, 5),
            g(&m, 6),
            g(&m, 7),
            zone(&m, 8)?,
        );
    }
    if m[3].len() == 1 {
        return Ok(None);
    }
    let (month, day) = if a > 12 { (b, a) } else { (a, b) };
    build(
        year(&m[3])?,
        month,
        day,
        g(&m, 4),
        g(&m, 5),
        g(&m, 6),
        g(&m, 7),
        zone(&m, 8)?,
    )
}

fn slash_ymd(s: &str) -> Parsed {
    let Some(m) = SLASH_YMD.captures(s) else {
        return Ok(None);
    };
    build(
        int(&m[1])?,
        int(&m[2])?,
        int(&m[3])?,
        g(&m, 4),
        g(&m, 5),
        g(&m, 6),
        g(&m, 7),
        zone(&m, 8)?,
    )
}

/// ZONE groups from `g`: offset sign/hours/minutes, then name.
fn zone(m: &Captures<'_>, i: usize) -> Result<Zone, DateTimeError> {
    if let Some(sign) = g(m, i) {
        return Ok(Some(Some(offset(sign, &m[i + 1], g(m, i + 2))?)));
    }
    if let Some(name) = g(m, i + 3) {
        return Ok(named_or_unknown(name));
    }
    Ok(Some(None))
}

fn named(name: &str) -> Option<ZoneOffset> {
    ZONE_NAMES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|&(_, h)| ZoneOffset::of_hours(h).expect("table offsets are valid"))
}

/// RFC 5322 4.3: an unknown zone name means zone unknown.
fn named_or_unknown(name: &str) -> Zone {
    match named(name) {
        Some(z) => Some(Some(z)),
        None if name.len() >= 2 => Some(None),
        None => None,
    }
}

fn offset(sign: &str, hh: &str, mm: Option<&str>) -> Result<ZoneOffset, DateTimeError> {
    let h = int(hh)? as i32;
    let min = mm.map(int).transpose()?.unwrap_or(0) as i32;
    let total = h * 60 + min;
    let neg = sign == "-";
    if min > 59
        || if neg {
            total > 12 * 60
        } else {
            total > 14 * 60
        }
    {
        return Err(DateTimeError("offset out of range".into()));
    }
    if neg {
        ZoneOffset::of_hours_minutes(-h, -min)
    } else {
        ZoneOffset::of_hours_minutes(h, min)
    }
}

fn month(name: &str) -> Option<u32> {
    // the regexes capture [A-Z]{3,9}: ASCII, so byte slicing is safe
    let p = name.get(..3)?;
    (0..12)
        .find(|&i| MONTHS[i] == p && month_name(i as u32 + 1).starts_with(name))
        .map(|i| i as u32 + 1)
}

/// Java `Integer.parseInt` on regex-matched ASCII digits.
fn int(s: &str) -> Result<u32, DateTimeError> {
    s.parse()
        .map_err(|_| DateTimeError(format!("For input string: \"{s}\"")))
}

fn year(y: &str) -> Result<u32, DateTimeError> {
    let v = int(y)?;
    Ok(if y.len() == 2 {
        if v < 50 { 2000 + v } else { 1900 + v }
    } else {
        v
    })
}

fn partial(year: u32, month: u32, p: Precision) -> Parsed {
    Ok(Some(ParsedDate {
        local: LocalDateTime::of(year as i32, month, 1, 12, 0, 0)?,
        offset: None,
        precision: p,
    }))
}

#[allow(clippy::too_many_arguments)] // mirrors the Java helper
fn build(
    year: u32,
    month: u32,
    day: u32,
    hh: Option<&str>,
    mi: Option<&str>,
    ss: Option<&str>,
    ampm: Option<&str>,
    zone: Zone,
) -> Parsed {
    let Some(zone) = zone else {
        return Ok(None);
    };
    let Some(hh) = hh else {
        return Ok(Some(ParsedDate {
            local: LocalDateTime::of(year as i32, month, day, 12, 0, 0)?,
            offset: None,
            precision: Precision::Day,
        }));
    };
    let mut hour = int(hh)?;
    if let Some(ap) = ampm {
        if !(1..=12).contains(&hour) {
            return Ok(None);
        }
        hour = hour % 12 + if ap == "P" { 12 } else { 0 };
    }
    let sec = ss.map(int).transpose()?.unwrap_or(0);
    let minute = int(mi.expect("minutes accompany hours"))?;
    Ok(Some(ParsedDate {
        local: LocalDateTime::of(year as i32, month, day, hour, minute, sec)?,
        offset: zone,
        precision: if ss.is_none() {
            Precision::Minute
        } else {
            Precision::Second
        },
    }))
}
