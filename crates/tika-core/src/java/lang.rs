// SPDX-License-Identifier: Apache-2.0

//! `java.lang` number parsing and `Character` queries, with Java's rules
//! (Unicode decimal digits count as digits; messages match the JDK).

use std::sync::LazyLock;

use regex::Regex;

/// Whether `c` is in one of `ranges` (sorted, inclusive).
fn in_ranges(ranges: &[(u32, u32)], c: u32) -> bool {
    let i = ranges.partition_point(|&(_, end)| end < c);
    ranges.get(i).is_some_and(|&(start, _)| start <= c)
}

/// `Character.isDigit(int)`: general category `Nd`, as JDK 21 has it.
pub fn is_digit(c: u32) -> bool {
    in_ranges(super::unicode_scripts::DIGITS, c)
}

/// `Character.isLetter(int)`, as JDK 21 has it.
pub fn is_letter(c: u32) -> bool {
    in_ranges(super::unicode_scripts::LETTERS, c)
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

/// `new String(bytes, StandardCharsets.UTF_8)`: the JDK's own decoder,
/// whose malformed-input replacement differs from Rust's lossy (WHATWG)
/// decoding: an encoded surrogate (`ED A0 80`) is one U+FFFD, and a
/// sequence cut off by the end of the input is one U+FFFD for all of it.
pub fn new_string_utf8(src: &[u8]) -> String {
    const REPL: char = '\u{FFFD}';
    let cont = |b: u8| b & 0xC0 == 0x80;
    let mut out = String::with_capacity(src.len());
    let sl = src.len();
    let mut sp = 0;
    while sp < sl {
        let b1 = src[sp];
        sp += 1;
        if b1 < 0x80 {
            out.push(char::from(b1));
        } else if b1 & 0xE0 == 0xC0 && b1 & 0x1E != 0 {
            // C2..DF
            if sp < sl {
                let b2 = src[sp];
                sp += 1;
                if !cont(b2) {
                    out.push(REPL);
                    sp -= 1;
                } else {
                    let c = (u32::from(b1 & 0x1F) << 6) | u32::from(b2 & 0x3F);
                    out.push(char::from_u32(c).unwrap_or(REPL));
                }
                continue;
            }
            out.push(REPL);
            break;
        } else if b1 & 0xF0 == 0xE0 {
            let malformed3_2 = |b2: u8| (b1 == 0xE0 && b2 & 0xE0 == 0x80) || !cont(b2);
            if sp + 1 < sl {
                let (b2, b3) = (src[sp], src[sp + 1]);
                sp += 2;
                if malformed3_2(b2) || !cont(b3) {
                    out.push(REPL);
                    // malformed3: 1 if the second byte is bad, else 2
                    sp = sp - 3 + if malformed3_2(b2) { 1 } else { 2 };
                } else {
                    let c = (u32::from(b1 & 0x0F) << 12)
                        | (u32::from(b2 & 0x3F) << 6)
                        | u32::from(b3 & 0x3F);
                    // a surrogate is malformed (all three bytes)
                    out.push(char::from_u32(c).unwrap_or(REPL));
                }
                continue;
            }
            if sp < sl && malformed3_2(src[sp]) {
                out.push(REPL);
                continue;
            }
            out.push(REPL);
            break;
        } else if b1 & 0xF8 == 0xF0 {
            let malformed4_2 = |b2: u8| {
                (b1 == 0xF0 && !(0x90..=0xBF).contains(&b2))
                    || (b1 == 0xF4 && b2 & 0xF0 != 0x80)
                    || !cont(b2)
            };
            if sp + 2 < sl {
                let (b2, b3, b4) = (src[sp], src[sp + 1], src[sp + 2]);
                sp += 3;
                let uc = (u32::from(b1 & 0x07) << 18)
                    | (u32::from(b2 & 0x3F) << 12)
                    | (u32::from(b3 & 0x3F) << 6)
                    | u32::from(b4 & 0x3F);
                if !cont(b2) || !cont(b3) || !cont(b4) || !(0x10000..=0x10FFFF).contains(&uc) {
                    out.push(REPL);
                    // malformed4
                    sp -= 4;
                    sp += if b1 > 0xF4 || malformed4_2(b2) {
                        1
                    } else if !cont(b3) {
                        2
                    } else {
                        3
                    };
                } else {
                    out.push(char::from_u32(uc).unwrap_or(REPL));
                }
                continue;
            }
            if b1 > 0xF4 || (sp < sl && malformed4_2(src[sp])) {
                out.push(REPL);
                continue;
            }
            sp += 1;
            if sp < sl && !cont(src[sp]) {
                out.push(REPL);
                continue;
            }
            out.push(REPL);
            break;
        } else {
            out.push(REPL);
        }
    }
    out
}

/// `Character.UnicodeScript`, as JDK 21 has it: a constant (by ordinal,
/// so ordering is the enum's).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UnicodeScript(u8);

impl UnicodeScript {
    pub const COMMON: UnicodeScript = UnicodeScript(0);
    pub const INHERITED: UnicodeScript = Self::named("INHERITED");
    pub const UNKNOWN: UnicodeScript = Self::named("UNKNOWN");

    const fn named(name: &str) -> UnicodeScript {
        let names = super::unicode_scripts::NAMES;
        let mut i = 0;
        while i < names.len() {
            if names[i].len() == name.len() {
                let (a, b) = (names[i].as_bytes(), name.as_bytes());
                let mut j = 0;
                while j < a.len() && a[j] == b[j] {
                    j += 1;
                }
                if j == a.len() {
                    return UnicodeScript(i as u8);
                }
            }
            i += 1;
        }
        panic!("no such script");
    }

    /// `UnicodeScript.of(codePoint)`; past U+10FFFF (Java:
    /// `IllegalArgumentException`) it is [`UNKNOWN`](Self::UNKNOWN).
    pub fn of(code_point: u32) -> UnicodeScript {
        if code_point > 0x10FFFF {
            return Self::UNKNOWN;
        }
        let ranges = super::unicode_scripts::RANGES;
        let i = ranges.partition_point(|&(start, _)| start <= code_point);
        UnicodeScript(ranges[i - 1].1)
    }

    /// `UnicodeScript.valueOf(name)`: the constant named exactly `name`.
    pub fn value_of(name: &str) -> Option<UnicodeScript> {
        super::unicode_scripts::NAMES
            .iter()
            .position(|&n| n == name)
            .map(|i| UnicodeScript(i as u8))
    }

    /// `values()`, in ordinal order.
    pub fn values() -> impl Iterator<Item = UnicodeScript> {
        (0..super::unicode_scripts::NAMES.len()).map(|i| UnicodeScript(i as u8))
    }

    /// `name()`: the constant's name (`LATIN`, `HAN`, ...).
    pub fn name(self) -> &'static str {
        super::unicode_scripts::NAMES[usize::from(self.0)]
    }

    pub fn ordinal(self) -> usize {
        usize::from(self.0)
    }
}

impl std::fmt::Display for UnicodeScript {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

static CASED_LETTER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A[\p{Lu}\p{Ll}\p{Lt}]\z").unwrap());

/// `Character.getType(int)` is `UPPERCASE_LETTER`, `LOWERCASE_LETTER` or
/// `TITLECASE_LETTER` (general category `Lu`, `Ll` or `Lt`; the regex
/// crate's Unicode version, which may differ from the JDK's).
pub fn is_cased_letter(c: u32) -> bool {
    char::from_u32(c).is_some_and(|ch| {
        let mut buf = [0u8; 4];
        CASED_LETTER.is_match(ch.encode_utf8(&mut buf))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unicode_script_and_is_letter_follow_jdk() {
        let of = |c: char| UnicodeScript::of(u32::from(c)).name();
        assert_eq!("LATIN", of('a'));
        assert_eq!("HAN", of('中'));
        assert_eq!("HIRAGANA", of('ひ'));
        assert_eq!("COMMON", of(' '));
        assert_eq!("INHERITED", of('\u{0301}'));
        assert_eq!("UNKNOWN", UnicodeScript::of(0x0378).name());
        assert_eq!("UNKNOWN", UnicodeScript::of(0x10FFFF).name());
        assert_eq!("ADLAM", of('𞤀'));
        assert_eq!(
            Some(UnicodeScript::COMMON),
            UnicodeScript::value_of("COMMON")
        );
        assert_eq!(None, UnicodeScript::value_of("NOT_A_SCRIPT"));
        assert!(UnicodeScript::of(u32::from('a')) < UnicodeScript::of(u32::from('中')));
        assert_eq!(164, UnicodeScript::values().count());
        assert!(is_letter(u32::from('a')) && is_letter(u32::from('中')));
        // CJK Extension I is Unicode 15.1; JDK 21 has 15.0
        assert!(!is_letter(0x2EBF0));
        assert!(!is_letter(u32::from('1')) && !is_letter(u32::from(' ')) && !is_letter(0x0301));
    }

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
