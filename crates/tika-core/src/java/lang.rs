// SPDX-License-Identifier: Apache-2.0

//! `java.lang` number parsing and `Character` queries, with Java's rules
//! (Unicode decimal digits count as digits; messages match the JDK).

use std::sync::LazyLock;

use regex::Regex;

static DECIMAL_DIGIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\A\p{Nd}\z").unwrap());

/// `Character.isDigit(int)`: general category `Nd`.
pub fn is_digit(c: u32) -> bool {
    char::from_u32(c).is_some_and(|ch| {
        let mut buf = [0u8; 4];
        DECIMAL_DIGIT.is_match(ch.encode_utf8(&mut buf))
    })
}

/// The value of an `Nd` digit: Unicode keeps every decimal digit set as a
/// contiguous run starting at its zero, so count back to the run's start.
fn decimal_value(c: u32) -> Option<u32> {
    if !is_digit(c) {
        return None;
    }
    let mut start = c;
    while start > 0 && is_digit(start - 1) {
        start -= 1;
    }
    Some((c - start) % 10)
}

/// `Character.digit(int, int)`: the value of `c` in `radix`, or `None`
/// (Java `-1`).
pub fn digit(c: u32, radix: u32) -> Option<u32> {
    if !(2..=36).contains(&radix) {
        return None;
    }
    let value = match c {
        0x41..=0x5A => Some(c - 0x41 + 10),
        0x61..=0x7A => Some(c - 0x61 + 10),
        // fullwidth Latin letters
        0xFF21..=0xFF3A => Some(c - 0xFF21 + 10),
        0xFF41..=0xFF5A => Some(c - 0xFF41 + 10),
        _ => decimal_value(c),
    };
    value.filter(|&v| v < radix)
}

/// `NumberFormatException.forInputString(s, radix)`'s message.
fn for_input_string(s: &str, radix: u32) -> String {
    if radix == 10 {
        format!("For input string: \"{s}\"")
    } else {
        format!("For input string: \"{s}\" under radix {radix}")
    }
}

/// Java's two's-complement parse: accumulate negatively so `MIN` fits.
fn parse_bounded(s: &str, radix: u32, min: i64, max: i64) -> Result<i64, String> {
    let err = || for_input_string(s, radix);
    // Java walks UTF-16 units; a supplementary char is two units that are
    // not digits, so it fails the same way here.
    let units: Vec<u16> = s.encode_utf16().collect();
    if units.is_empty() {
        return Err(err());
    }
    let mut negative = false;
    let mut i = 0;
    let mut limit = -max;
    if units[0] < u16::from(b'0') {
        if units[0] == u16::from(b'-') {
            negative = true;
            limit = min;
        } else if units[0] != u16::from(b'+') {
            return Err(err());
        }
        if units.len() == 1 {
            return Err(err());
        }
        i = 1;
    }
    let radix_i = i64::from(radix);
    let mult_min = limit / radix_i;
    let mut result: i64 = 0;
    while i < units.len() {
        let d = digit(u32::from(units[i]), radix).ok_or_else(err)?;
        i += 1;
        if result < mult_min {
            return Err(err());
        }
        result *= radix_i;
        let d = i64::from(d);
        if result < limit + d {
            return Err(err());
        }
        result -= d;
    }
    Ok(if negative { result } else { -result })
}

/// `Integer.parseInt(s, radix)`; `Err` is the `NumberFormatException`
/// message.
pub fn parse_int(s: &str, radix: u32) -> Result<i32, String> {
    parse_bounded(s, radix, i64::from(i32::MIN), i64::from(i32::MAX)).map(|v| v as i32)
}

/// `Long.parseLong(s, radix)`.
pub fn parse_long(s: &str, radix: u32) -> Result<i64, String> {
    // i64 range: accumulate in i128 to keep the negative-accumulation trick
    let err = || for_input_string(s, radix);
    let units: Vec<u16> = s.encode_utf16().collect();
    if units.is_empty() {
        return Err(err());
    }
    let mut negative = false;
    let mut i = 0;
    if units[0] < u16::from(b'0') {
        if units[0] == u16::from(b'-') {
            negative = true;
        } else if units[0] != u16::from(b'+') {
            return Err(err());
        }
        if units.len() == 1 {
            return Err(err());
        }
        i = 1;
    }
    let mut result: i128 = 0;
    while i < units.len() {
        let d = digit(u32::from(units[i]), radix).ok_or_else(err)?;
        i += 1;
        result = result * i128::from(radix) + i128::from(d);
        if result > i128::from(i64::MAX) + 1 {
            return Err(err());
        }
    }
    let value = if negative { -result } else { result };
    i64::try_from(value).map_err(|_| err())
}

/// `Character.toUpperCase(int)`: the simple (single code point) mapping.
pub fn to_upper_case(c: u32) -> u32 {
    simple(c, char::to_uppercase)
}

/// `Character.toLowerCase(int)`: the simple (single code point) mapping.
pub fn to_lower_case(c: u32) -> u32 {
    simple(c, char::to_lowercase)
}

fn simple<I: Iterator<Item = char>>(c: u32, f: fn(char) -> I) -> u32 {
    let Some(ch) = char::from_u32(c) else {
        return c;
    };
    let mut mapped = f(ch);
    match (mapped.next(), mapped.next()) {
        (Some(m), None) => u32::from(m),
        // a multi-char full mapping has no simple mapping
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_int_follows_java() {
        assert_eq!(Ok(-255), parse_int("-ff", 16));
        assert_eq!(Ok(i32::MIN), parse_int("-2147483648", 10));
        assert_eq!(Ok(7), parse_int("+7", 10));
        assert_eq!(Ok(3), parse_int("\u{0663}", 10), "Arabic-Indic three");
        assert_eq!(
            Err("For input string: \"2147483648\"".to_string()),
            parse_int("2147483648", 10)
        );
        assert_eq!(
            Err("For input string: \"8\" under radix 8".to_string()),
            parse_int("8", 8)
        );
        assert!(parse_int("", 10).is_err());
        assert!(parse_int("-", 10).is_err());
        assert_eq!(Ok(i64::MIN), parse_long("-9223372036854775808", 10));
        assert!(parse_long("9223372036854775808", 10).is_err());
        assert_eq!(Ok(0xFFFF_FFFF), parse_long("ffffffff", 16));
    }

    #[test]
    fn character_queries() {
        assert!(is_digit(u32::from('7')));
        assert!(is_digit(0xFF19), "fullwidth nine");
        assert!(!is_digit(u32::from('a')));
        assert_eq!(Some(9), digit(0xFF19, 10));
        assert_eq!(Some(35), digit(u32::from('z'), 36));
        assert_eq!(None, digit(u32::from('8'), 8));
        assert_eq!(0xC0, to_upper_case(0xE0));
        assert_eq!(0x178, to_upper_case(0xFF), "ÿ uppercases outside Latin-1");
        assert_eq!(0xDF, to_upper_case(0xDF), "ß has no simple uppercase");
    }
}
