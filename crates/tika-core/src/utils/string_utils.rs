// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.utils.StringUtils` (a commons-lang subset).
//!
//! Lengths count UTF-16 units, as Java's `String.length()`. Padding or
//! repeating that would cut a surrogate pair in two leaves a U+FFFD where
//! Java leaves the lone surrogate, which a Rust `str` cannot hold.

use crate::java::java_is_blank;

/// `EMPTY`.
pub const EMPTY: &str = "";

/// `SPACE`.
pub const SPACE: &str = " ";

/// `PAD_LIMIT`: the longest padding built by repeating one character.
pub const PAD_LIMIT: i32 = 10000;

fn units(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn decode(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}

/// `isEmpty(cs)`: `None` or empty.
pub fn is_empty(cs: Option<&str>) -> bool {
    cs.is_none_or(str::is_empty)
}

/// `isBlank(s)`: `None`, empty, or only whitespace (Java
/// `String.isBlank`).
pub fn is_blank(s: Option<&str>) -> bool {
    s.is_none_or(java_is_blank)
}

/// `leftPad(str, size, padStr)`: `str` padded on the left with `pad_str`
/// (a space when `None` or empty) to `size` characters; `str` itself when
/// it is that long already.
pub fn left_pad(s: Option<&str>, size: i32, pad_str: Option<&str>) -> Option<String> {
    let s = s?;
    let pad_str = pad_str.filter(|p| !p.is_empty()).unwrap_or(SPACE);
    let pad = units(pad_str);
    let pad_len = pad.len() as i32;
    let str_len = units(s).len() as i32;
    let pads = size - str_len;
    if pads <= 0 {
        return Some(s.to_string());
    }
    if pad_len == 1 && pads <= PAD_LIMIT {
        return Some(format!("{}{s}", decode(&vec![pad[0]; pads as usize])));
    }
    let padding: Vec<u16> = if pads == pad_len {
        pad
    } else if pads < pad_len {
        pad[..pads as usize].to_vec()
    } else {
        (0..pads as usize).map(|i| pad[i % pad.len()]).collect()
    };
    Some(format!("{}{s}", decode(&padding)))
}

/// `leftPad(str, size, padChar)`.
pub fn left_pad_char(s: Option<&str>, size: i32, pad_char: char) -> Option<String> {
    let s = s?;
    let pads = size - units(s).len() as i32;
    if pads <= 0 {
        return Some(s.to_string());
    }
    if pads > PAD_LIMIT {
        return left_pad(Some(s), size, Some(pad_char.encode_utf8(&mut [0; 4])));
    }
    Some(format!("{}{s}", repeat_char(pad_char, pads)))
}

/// `repeat(ch, repeat)`: `ch` that many times; empty for zero or less.
/// (Java's `char` is one UTF-16 unit; a supplementary `char` here is
/// repeated whole.)
pub fn repeat_char(ch: char, repeat: i32) -> String {
    if repeat <= 0 {
        return EMPTY.to_string();
    }
    std::iter::repeat_n(ch, repeat as usize).collect()
}

/// `repeat(str, repeat)`: `str` that many times; empty for zero or less.
pub fn repeat(s: Option<&str>, repeat: i32) -> Option<String> {
    let s = s?;
    if repeat <= 0 {
        return Some(EMPTY.to_string());
    }
    Some(s.repeat(repeat as usize))
}

/// `joinWith(delimiter, lines)`.
pub fn join_with<S: AsRef<str>>(delimiter: &str, lines: &[S]) -> String {
    let mut sb = String::new();
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            sb.push_str(delimiter);
        }
        sb.push_str(line.as_ref());
    }
    sb
}
