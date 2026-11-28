// SPDX-License-Identifier: Apache-2.0

//! The subset of `java.time` that Tika's date code uses: `Instant`,
//! `LocalDateTime` (second precision) and `ZoneOffset`, on the proleptic
//! Gregorian calendar, with Java's validation and `toString` forms.

use std::fmt;

/// Java `DateTimeException`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateTimeError(pub String);

impl fmt::Display for DateTimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for DateTimeError {}

/// Java `Year.MIN_VALUE` / `Year.MAX_VALUE`.
const MIN_YEAR: i64 = -999_999_999;
const MAX_YEAR: i64 = 999_999_999;

/// Days since 1970-01-01 (Howard Hinnant's `days_from_civil`).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = i64::from((m + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Inverse of [`days_from_civil`]: `(year, month, day)`.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn is_leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

fn month_length(y: i64, m: u32) -> u32 {
    match m {
        2 if is_leap(y) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Java's year rendering in ISO forms: 4 digits, `-` below zero, `+` above 9999.
fn fmt_year(f: &mut fmt::Formatter<'_>, year: i64) -> fmt::Result {
    if year > 9999 {
        write!(f, "+{year}")
    } else if year < 0 {
        write!(f, "-{:04}", -year)
    } else {
        write!(f, "{year:04}")
    }
}

/// Java `ZoneOffset` (whole minutes are all Tika uses).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ZoneOffset {
    total_seconds: i32,
}

impl ZoneOffset {
    pub const UTC: ZoneOffset = ZoneOffset { total_seconds: 0 };

    /// Java `ZoneOffset.ofHoursMinutes`: both parts must carry the same
    /// sign and the total must lie within ±18:00.
    pub fn of_hours_minutes(hours: i32, minutes: i32) -> Result<ZoneOffset, DateTimeError> {
        if !(-18..=18).contains(&hours) {
            return Err(DateTimeError(format!(
                "Zone offset hours not in valid range: value {hours} is not in the range -18 to 18"
            )));
        }
        if (hours > 0 && minutes < 0)
            || (hours < 0 && minutes > 0)
            || !(-59..=59).contains(&minutes)
        {
            return Err(DateTimeError(
                "Zone offset minutes and seconds must have the same sign".into(),
            ));
        }
        let total = hours * 3600 + minutes * 60;
        if total.abs() > 18 * 3600 {
            return Err(DateTimeError(
                "Zone offset not in valid range: -18:00 to +18:00".into(),
            ));
        }
        Ok(ZoneOffset {
            total_seconds: total,
        })
    }

    pub fn of_hours(hours: i32) -> Result<ZoneOffset, DateTimeError> {
        Self::of_hours_minutes(hours, 0)
    }

    pub fn total_seconds(&self) -> i32 {
        self.total_seconds
    }
}

/// Java `ZoneOffset.toString`: `Z`, `+01:00`, `-05:30`.
impl fmt::Display for ZoneOffset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.total_seconds == 0 {
            return f.write_str("Z");
        }
        let abs = self.total_seconds.unsigned_abs();
        let sign = if self.total_seconds < 0 { '-' } else { '+' };
        write!(f, "{sign}{:02}:{:02}", abs / 3600, abs / 60 % 60)?;
        if !abs.is_multiple_of(60) {
            write!(f, ":{:02}", abs % 60)?;
        }
        Ok(())
    }
}

/// Java `LocalDateTime` at second precision (Tika never keeps fractions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocalDateTime {
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
}

impl LocalDateTime {
    /// Java `LocalDateTime.of(y, M, d, H, m, s)`: every field is range
    /// checked and the day must exist in that month (proleptic Gregorian).
    pub fn of(
        year: i32,
        month: u32,
        day: u32,
        hour: u32,
        minute: u32,
        second: u32,
    ) -> Result<LocalDateTime, DateTimeError> {
        fn check(name: &str, v: i64, lo: i64, hi: i64) -> Result<(), DateTimeError> {
            if (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(DateTimeError(format!(
                    "Invalid value for {name} (valid values {lo} - {hi}): {v}"
                )))
            }
        }
        check("Year", year.into(), MIN_YEAR, MAX_YEAR)?;
        check("MonthOfYear", month.into(), 1, 12)?;
        check("DayOfMonth", day.into(), 1, 31)?;
        check("HourOfDay", hour.into(), 0, 23)?;
        check("MinuteOfHour", minute.into(), 0, 59)?;
        check("SecondOfMinute", second.into(), 0, 59)?;
        if day > month_length(year.into(), month) {
            return Err(DateTimeError(if day == 29 {
                format!("Invalid date 'February 29' as '{year}' is not a leap year")
            } else {
                format!("Invalid date '{} {day}'", MONTH_NAMES[month as usize - 1])
            }));
        }
        Ok(LocalDateTime {
            year,
            month: month as u8,
            day: day as u8,
            hour: hour as u8,
            minute: minute as u8,
            second: second as u8,
        })
    }

    pub fn year(&self) -> i32 {
        self.year
    }
    pub fn month(&self) -> u32 {
        self.month.into()
    }
    pub fn day(&self) -> u32 {
        self.day.into()
    }
    pub fn hour(&self) -> u32 {
        self.hour.into()
    }
    pub fn minute(&self) -> u32 {
        self.minute.into()
    }
    pub fn second(&self) -> u32 {
        self.second.into()
    }

    /// Java `toEpochSecond(offset)`.
    pub fn to_epoch_second(&self, offset: ZoneOffset) -> i64 {
        let days = days_from_civil(self.year.into(), self.month.into(), self.day.into());
        days * 86_400
            + i64::from(self.hour) * 3600
            + i64::from(self.minute) * 60
            + i64::from(self.second)
            - i64::from(offset.total_seconds)
    }

    /// Java `toInstant(offset)`.
    pub fn to_instant(&self, offset: ZoneOffset) -> Instant {
        Instant {
            seconds: self.to_epoch_second(offset),
            nanos: 0,
        }
    }
}

const MONTH_NAMES: [&str; 12] = [
    "JANUARY",
    "FEBRUARY",
    "MARCH",
    "APRIL",
    "MAY",
    "JUNE",
    "JULY",
    "AUGUST",
    "SEPTEMBER",
    "OCTOBER",
    "NOVEMBER",
    "DECEMBER",
];

/// Java `Month.of(m).name()`.
pub fn month_name(month: u32) -> &'static str {
    MONTH_NAMES[month as usize - 1]
}

/// Java `LocalDateTime.toString`: seconds omitted when zero.
impl fmt::Display for LocalDateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt_year(f, self.year.into())?;
        write!(
            f,
            "-{:02}-{:02}T{:02}:{:02}",
            self.month, self.day, self.hour, self.minute
        )?;
        if self.second != 0 {
            write!(f, ":{:02}", self.second)?;
        }
        Ok(())
    }
}

/// Java `Instant`: seconds since the epoch plus nanoseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Instant {
    seconds: i64,
    nanos: u32,
}

impl Instant {
    pub const EPOCH: Instant = Instant {
        seconds: 0,
        nanos: 0,
    };
    /// `-1000000000-01-01T00:00:00Z`.
    pub const MIN: Instant = Instant {
        seconds: -31_557_014_167_219_200,
        nanos: 0,
    };
    /// `+1000000000-12-31T23:59:59.999999999Z`.
    pub const MAX: Instant = Instant {
        seconds: 31_556_889_864_403_199,
        nanos: 999_999_999,
    };

    /// Java `Instant.ofEpochSecond`; `None` outside `MIN..=MAX`.
    pub fn of_epoch_second(seconds: i64) -> Option<Instant> {
        (Self::MIN.seconds..=Self::MAX.seconds)
            .contains(&seconds)
            .then_some(Instant { seconds, nanos: 0 })
    }

    /// Java `Instant.ofEpochMilli` (every `i64` is in range).
    pub fn of_epoch_milli(millis: i64) -> Instant {
        Instant {
            seconds: millis.div_euclid(1000),
            nanos: millis.rem_euclid(1000) as u32 * 1_000_000,
        }
    }

    pub fn epoch_second(&self) -> i64 {
        self.seconds
    }
    pub fn nano(&self) -> u32 {
        self.nanos
    }

    /// Java `toEpochMilli`; `None` where Java throws `ArithmeticException`.
    pub fn to_epoch_milli(&self) -> Option<i64> {
        let ms = i64::from(self.nanos / 1_000_000);
        if self.seconds < 0 && self.nanos > 0 {
            (self.seconds + 1).checked_mul(1000)?.checked_add(ms - 1000)
        } else {
            self.seconds.checked_mul(1000)?.checked_add(ms)
        }
    }

    /// Java `truncatedTo(ChronoUnit.SECONDS)`.
    pub fn truncated_to_seconds(self) -> Instant {
        Instant {
            seconds: self.seconds,
            nanos: 0,
        }
    }

    /// Java `LocalDateTime.ofInstant(this, ZoneOffset.UTC)`, fraction dropped.
    pub fn utc_date_time(&self) -> LocalDateTime {
        let days = self.seconds.div_euclid(86_400);
        let secs = self.seconds.rem_euclid(86_400) as u32;
        let (y, m, d) = civil_from_days(days);
        // MIN..=MAX keeps the year within i32.
        LocalDateTime {
            year: y as i32,
            month: m as u8,
            day: d as u8,
            hour: (secs / 3600) as u8,
            minute: (secs / 60 % 60) as u8,
            second: (secs % 60) as u8,
        }
    }

    /// Year at UTC (`atOffset(ZoneOffset.UTC).getYear()`).
    pub fn utc_year(&self) -> i32 {
        self.utc_date_time().year
    }

    /// Java `Instant.parse` for the forms it prints:
    /// `[+-]yyyy-MM-ddTHH:mm:ss[.fffffffff]Z` (a `+` is required above 9999).
    pub fn parse(s: &str) -> Option<Instant> {
        let rest = s.strip_suffix('Z')?;
        let (date, time) = rest.split_once('T')?;
        let (sign, date) = match date.as_bytes().first()? {
            b'+' => (1, &date[1..]),
            b'-' => (-1, &date[1..]),
            _ => (1, date),
        };
        let mut dp = date.split('-');
        let (ys, ms, ds) = (dp.next()?, dp.next()?, dp.next()?);
        if dp.next().is_some() || ys.len() < 4 || (ys.len() > 4 && !s.starts_with(['+', '-'])) {
            return None;
        }
        let digits = |t: &str, n: usize| t.len() == n && t.bytes().all(|b| b.is_ascii_digit());
        if !ys.bytes().all(|b| b.is_ascii_digit()) || !digits(ms, 2) || !digits(ds, 2) {
            return None;
        }
        let (hms, frac) = match time.split_once('.') {
            Some((a, b)) if (1..=9).contains(&b.len()) && b.bytes().all(|c| c.is_ascii_digit()) => {
                (a, Some(b))
            }
            Some(_) => return None,
            None => (time, None),
        };
        let mut tp = hms.split(':');
        let (hs, mis, ss) = (tp.next()?, tp.next()?, tp.next()?);
        if tp.next().is_some() || !digits(hs, 2) || !digits(mis, 2) || !digits(ss, 2) {
            return None;
        }
        let year: i64 = sign * ys.parse::<i64>().ok()?;
        let year = i32::try_from(year).ok()?;
        let ldt = LocalDateTime::of(
            year,
            ms.parse().ok()?,
            ds.parse().ok()?,
            hs.parse().ok()?,
            mis.parse().ok()?,
            ss.parse().ok()?,
        )
        .ok()?;
        let nanos = match frac {
            Some(f) => f.parse::<u32>().ok()? * 10u32.pow(9 - f.len() as u32),
            None => 0,
        };
        let seconds = ldt.to_epoch_second(ZoneOffset::UTC);
        let i = Instant { seconds, nanos };
        (Self::MIN..=Self::MAX).contains(&i).then_some(i)
    }
}

/// Java `Instant.toString` (`DateTimeFormatter.ISO_INSTANT`): seconds always
/// printed; a fraction in groups of 3 digits only when non-zero.
impl fmt::Display for Instant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let l = self.utc_date_time();
        fmt_year(f, l.year.into())?;
        write!(
            f,
            "-{:02}-{:02}T{:02}:{:02}:{:02}",
            l.month, l.day, l.hour, l.minute, l.second
        )?;
        let n = self.nanos;
        if n > 0 {
            if n.is_multiple_of(1_000_000) {
                write!(f, ".{:03}", n / 1_000_000)?;
            } else if n.is_multiple_of(1000) {
                write!(f, ".{:06}", n / 1000)?;
            } else {
                write!(f, ".{n:09}")?;
            }
        }
        f.write_str("Z")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_round_trip() {
        for days in [-719_468, -1, 0, 1, 10_957, 2_932_896, -2_932_897] {
            let (y, m, d) = civil_from_days(days);
            assert_eq!(days_from_civil(y, m, d), days);
        }
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
    }

    #[test]
    fn instant_to_string_like_java() {
        assert_eq!(Instant::EPOCH.to_string(), "1970-01-01T00:00:00Z");
        assert_eq!(
            Instant::of_epoch_milli(1050).to_string(),
            "1970-01-01T00:00:01.050Z"
        );
        assert_eq!(
            Instant::of_epoch_milli(-1).to_string(),
            "1969-12-31T23:59:59.999Z"
        );
        assert_eq!(Instant::MIN.to_string(), "-1000000000-01-01T00:00:00Z");
        assert_eq!(
            Instant::MAX.to_string(),
            "+1000000000-12-31T23:59:59.999999999Z"
        );
        let far = Instant::parse("+31135-02-07T00:18:29Z").unwrap();
        assert_eq!(far.to_string(), "+31135-02-07T00:18:29Z");
        assert_eq!(far.utc_year(), 31135);
        assert_eq!(
            Instant::parse("0004-12-31T23:00:00Z").unwrap().to_string(),
            "0004-12-31T23:00:00Z"
        );
        assert_eq!(Instant::parse("12345-01-01T00:00:00Z"), None);
    }

    #[test]
    fn epoch_milli_like_java() {
        assert_eq!(Instant::of_epoch_milli(-1).to_epoch_milli(), Some(-1));
        assert_eq!(
            Instant::of_epoch_milli(i64::MIN).to_epoch_milli(),
            Some(i64::MIN)
        );
        assert_eq!(Instant::MAX.to_epoch_milli(), None);
        assert_eq!(Instant::MIN.to_epoch_milli(), None);
    }

    #[test]
    fn local_date_time_validation_and_display() {
        assert!(LocalDateTime::of(2016, 2, 30, 0, 0, 0).is_err());
        assert!(LocalDateTime::of(2015, 2, 29, 0, 0, 0).is_err());
        assert!(LocalDateTime::of(2016, 2, 29, 0, 0, 0).is_ok());
        assert!(LocalDateTime::of(1900, 2, 29, 0, 0, 0).is_err());
        assert!(LocalDateTime::of(2016, 13, 1, 0, 0, 0).is_err());
        assert!(LocalDateTime::of(2016, 1, 1, 24, 0, 0).is_err());
        let l = LocalDateTime::of(2010, 1, 10, 13, 0, 0).unwrap();
        assert_eq!(l.to_string(), "2010-01-10T13:00");
        let l = LocalDateTime::of(2010, 1, 10, 13, 0, 19).unwrap();
        assert_eq!(l.to_string(), "2010-01-10T13:00:19");
    }

    #[test]
    fn zone_offset_like_java() {
        assert_eq!(ZoneOffset::of_hours(0).unwrap(), ZoneOffset::UTC);
        assert_eq!(ZoneOffset::UTC.to_string(), "Z");
        assert_eq!(
            ZoneOffset::of_hours_minutes(5, 30).unwrap().to_string(),
            "+05:30"
        );
        assert_eq!(
            ZoneOffset::of_hours_minutes(-6, -0).unwrap().to_string(),
            "-06:00"
        );
        assert!(ZoneOffset::of_hours_minutes(-6, 30).is_err());
        assert!(ZoneOffset::of_hours(19).is_err());
    }
}
