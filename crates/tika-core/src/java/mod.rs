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
pub mod util;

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

/// Java `String.compareTo`: UTF-16 code unit order (differs from `str`
/// byte order only when non-BMP characters meet U+E000..=U+FFFF).
pub fn java_compare(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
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
