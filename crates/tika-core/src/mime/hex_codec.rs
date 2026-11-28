// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.mime.HexCoDec`: hex encoding and decoding.
//!
//! Java works on `char[]`, UTF-16 units; the slice forms here take
//! `&[u16]`, and [`decode`] counts a string's length in UTF-16 units as
//! Java's `toCharArray()` does. Indices outside the array panic (Java's
//! `ArrayIndexOutOfBoundsException`); a bad length or character is an
//! [`HexError`] with Java's `IllegalArgumentException` message.

use std::fmt;

const HEX_CHARS: [u8; 16] = *b"0123456789abcdef";

/// Java's `IllegalArgumentException` from decoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HexError {
    /// `Length must be even`
    OddLength,
    /// `Not a hex char - '<ch>'`; a lone surrogate is U+FFFD
    NotAHexChar(char),
}

impl fmt::Display for HexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HexError::OddLength => f.write_str("Length must be even"),
            HexError::NotAHexChar(ch) => write!(f, "Not a hex char - '{ch}'"),
        }
    }
}

impl std::error::Error for HexError {}

fn hex_char_to_nibble(ch: u16) -> Result<u8, HexError> {
    match ch {
        0x30..=0x39 => Ok((ch - 0x30) as u8),
        0x61..=0x66 => Ok((ch - 0x61 + 10) as u8),
        0x41..=0x46 => Ok((ch - 0x41 + 10) as u8),
        _ => Err(HexError::NotAHexChar(
            char::from_u32(ch.into()).unwrap_or(char::REPLACEMENT_CHARACTER),
        )),
    }
}

/// `decode(String hexValue)`.
pub fn decode(hex_value: &str) -> Result<Vec<u8>, HexError> {
    decode_chars(&hex_value.encode_utf16().collect::<Vec<u16>>())
}

/// `decode(char[] hexChars)`.
pub fn decode_chars(hex_chars: &[u16]) -> Result<Vec<u8>, HexError> {
    decode_range(hex_chars, 0, hex_chars.len())
}

/// `decode(char[] hexChars, int startIndex, int length)`: the odd length
/// is checked first, then each pair in turn.
pub fn decode_range(
    hex_chars: &[u16],
    start_index: usize,
    length: usize,
) -> Result<Vec<u8>, HexError> {
    if length & 1 != 0 {
        return Err(HexError::OddLength);
    }
    let mut result = Vec::with_capacity(length / 2);
    let mut i = start_index;
    for _ in 0..length / 2 {
        let high = hex_char_to_nibble(hex_chars[i])?;
        let low = hex_char_to_nibble(hex_chars[i + 1])?;
        // (byte) (high * 16 + low)
        result.push(high * 16 + low);
        i += 2;
    }
    Ok(result)
}

/// `encode(byte[] bites)`: lower-case hex.
pub fn encode(bites: &[u8]) -> String {
    encode_range(bites, 0, bites.len())
}

/// `encode(byte[] bites, int startIndex, int length)`.
pub fn encode_range(bites: &[u8], start_index: usize, length: usize) -> String {
    let mut result = String::with_capacity(length * 2);
    for &bite in &bites[start_index..start_index + length] {
        result.push(char::from(HEX_CHARS[usize::from(bite >> 4)]));
        result.push(char::from(HEX_CHARS[usize::from(bite & 0xf)]));
    }
    result
}
