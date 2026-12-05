// SPDX-License-Identifier: Apache-2.0

//! Helpers that reproduce Java standard-library semantics.

pub mod io;
pub mod lang;
pub mod locale;
pub mod net;
pub mod nio;
pub mod regex;
pub mod security;
pub mod time;
mod unicode_blocks;
mod unicode_scripts;
mod url;
pub mod util;
pub mod xml;

/// Java `String.trim()`: strips every leading/trailing char `<= U+0020`
/// (ASCII control chars included), not Unicode whitespace.
pub fn java_trim(s: &str) -> &str {
    s.trim_matches(|c: char| c <= '\u{20}')
}

/// Java `Character.isWhitespace(int)`: Unicode space/line/paragraph
/// separators except the non-breaking ones, plus `\t \n \u{B} \f \r` and
/// U+001C..U+001F.
pub fn java_is_whitespace(c: char) -> bool {
    match c {
        '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | '\u{1C}'..='\u{1F}' => true,
        '\u{A0}' | '\u{2007}' | '\u{202F}' => false,
        // Unicode Zs, Zl, Zp
        ' '
        | '\u{1680}'
        | '\u{2000}'..='\u{200A}'
        | '\u{2028}'
        | '\u{2029}'
        | '\u{205F}'
        | '\u{3000}' => true,
        _ => false,
    }
}

/// Java `Character.isSpaceChar(int)`: Unicode space, line and paragraph
/// separators (Zs, Zl, Zp), the non-breaking ones included.
pub fn java_is_space_char(c: char) -> bool {
    matches!(
        c,
        ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}' | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
    )
}

/// Java `String.strip()`: trims [`java_is_whitespace`] characters.
pub fn java_strip(s: &str) -> &str {
    s.trim_matches(java_is_whitespace)
}

/// Java `String.isBlank()`.
pub fn java_is_blank(s: &str) -> bool {
    s.chars().all(java_is_whitespace)
}

/// Java `String.length()`: UTF-16 code units.
pub fn java_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Java `String.equalsIgnoreCase`: char by char, by upper then lower
/// case.
pub fn java_equals_ignore_case(a: &str, b: &str) -> bool {
    let (a, b): (Vec<u16>, Vec<u16>) = (a.encode_utf16().collect(), b.encode_utf16().collect());
    a.len() == b.len()
        && a.iter().zip(&b).all(|(&x, &y)| {
            if x == y {
                return true;
            }
            let (Some(x), Some(y)) = (char::from_u32(x.into()), char::from_u32(y.into())) else {
                return false;
            };
            let upper = |c: char| c.to_uppercase().next().unwrap_or(c);
            let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
            upper(x) == upper(y) || lower(upper(x)) == lower(upper(y))
        })
}

/// Java `String.compareTo`: UTF-16 code unit order (differs from `str`
/// byte order only when non-BMP characters meet U+E000..=U+FFFF).
pub fn java_compare(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// Java `String.format(Locale.ROOT, "%.<precision>f", v)` (also
/// `Locale.US`): the shortest decimal digits of `v`, rounded half-up to
/// `precision` fraction digits (Rust's `{:.N}` rounds the exact binary
/// value half-to-even, so `0.0625` would print `0.062`, not Java's
/// `0.063`). `NaN` and `Infinity` as Java; the sign of a negative value
/// that rounds to zero is kept (`-0.000`).
pub fn java_format_fixed(v: f64, precision: usize) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    let sign = if v.is_sign_negative() { "-" } else { "" };
    // the shortest digits d1 d2 ... with v = 0.d1d2... * 10^point
    let (mut digits, point): (Vec<u8>, i32) = if v == 0.0 {
        (vec![0], 1)
    } else {
        let sci = format!("{:e}", v.abs());
        let (mantissa, exp) = sci.split_once('e').expect("{:e} has an exponent");
        let exp: i32 = exp.parse().expect("integer exponent");
        let digits = mantissa
            .bytes()
            .filter(u8::is_ascii_digit)
            .map(|b| b - b'0')
            .collect();
        (digits, exp + 1)
    };
    // as integer and fraction digits, the fraction padded to `precision + 1`
    let mut int_digits: Vec<u8> = Vec::new();
    let mut frac_digits: Vec<u8> = Vec::new();
    if point > 0 {
        let point = point as usize;
        if digits.len() < point {
            digits.resize(point, 0);
        }
        int_digits.extend_from_slice(&digits[..point]);
        frac_digits.extend_from_slice(&digits[point..]);
    } else {
        frac_digits.extend(std::iter::repeat_n(0, (-point) as usize));
        frac_digits.extend_from_slice(&digits);
    }
    if int_digits.is_empty() {
        int_digits.push(0);
    }
    let round_up = frac_digits.get(precision).is_some_and(|&d| d >= 5);
    frac_digits.resize(precision, 0);
    if round_up {
        // carry through the fraction, then the integer part
        let mut carry = true;
        for d in frac_digits
            .iter_mut()
            .rev()
            .chain(int_digits.iter_mut().rev())
        {
            if !carry {
                break;
            }
            if *d == 9 {
                *d = 0;
            } else {
                *d += 1;
                carry = false;
            }
        }
        if carry {
            int_digits.insert(0, 1);
        }
    }
    let int: String = int_digits.iter().map(|d| char::from(b'0' + d)).collect();
    let int = int.trim_start_matches('0');
    let int = if int.is_empty() { "0" } else { int };
    if precision == 0 {
        return format!("{sign}{int}");
    }
    let frac: String = frac_digits.iter().map(|d| char::from(b'0' + d)).collect();
    format!("{sign}{int}.{frac}")
}

/// Java `Double.toString(double)` (JDK 19+ shortest-repr algorithm).
///
/// Decimal notation for `1e-3 <= |v| < 1e7`, otherwise computerized
/// scientific notation (`1.0E7`, `1.0E-4`); always at least one fraction digit.
pub fn java_double_to_string(v: f64) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if v == 0.0 {
        return if v.is_sign_negative() { "-0.0" } else { "0.0" }.into();
    }
    // Rust's `{:e}` is the shortest round-tripping representation, like Java.
    let sci = format!("{:e}", v.abs());
    let (mantissa, exp) = sci.split_once('e').expect("{:e} has an exponent");
    let exp: i32 = exp.parse().expect("integer exponent");
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let sign = if v < 0.0 { "-" } else { "" };
    let abs = v.abs();
    if (1e-3..1e7).contains(&abs) {
        if exp >= 0 {
            let int_len = exp as usize + 1;
            if digits.len() > int_len {
                format!("{sign}{}.{}", &digits[..int_len], &digits[int_len..])
            } else {
                let zeros = "0".repeat(int_len - digits.len());
                format!("{sign}{digits}{zeros}.0")
            }
        } else {
            let zeros = "0".repeat((-exp - 1) as usize);
            format!("{sign}0.{zeros}{digits}")
        }
    } else {
        let (first, rest) = digits.split_at(1);
        let rest = if rest.is_empty() { "0" } else { rest };
        format!("{sign}{first}.{rest}E{exp}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_controls_not_unicode_space() {
        assert_eq!(java_trim("\r\n\t a \u{1}"), "a");
        assert_eq!(java_trim("\u{a0}a\u{a0}"), "\u{a0}a\u{a0}");
    }

    #[test]
    fn whitespace_and_blank() {
        assert!(java_is_blank(""));
        assert!(java_is_blank(" \t\u{2003}"));
        assert!(!java_is_blank("\u{a0}"));
        assert!(!java_is_whitespace('x'));
    }

    #[test]
    fn double_to_string_matches_java() {
        for (v, s) in [
            (1.0, "1.0"),
            (3.5, "3.5"),
            (100.0, "100.0"),
            (1234567.0, "1234567.0"),
            (1.0e7, "1.0E7"),
            (1.2345e7, "1.2345E7"),
            (0.001, "0.001"),
            (0.0015, "0.0015"),
            (1.0e-4, "1.0E-4"),
            (0.1 + 0.2, "0.30000000000000004"),
            (-2.5, "-2.5"),
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (f64::NAN, "NaN"),
            (f64::NEG_INFINITY, "-Infinity"),
            (f64::MAX, "1.7976931348623157E308"),
            (f64::MIN_POSITIVE, "2.2250738585072014E-308"),
        ] {
            assert_eq!(java_double_to_string(v), s, "{v:?}");
        }
    }
}
