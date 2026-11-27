// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.MagicDetector`.

use std::fmt;
use std::io::{self, Read};

use crate::detect::Detector;
use crate::io::TikaInputStream;
use crate::java::io::InputStream;
use crate::java::lang;
use crate::java::regex::{CASE_INSENSITIVE, Latin1Regex, Latin1Text};
use crate::metadata::Metadata;
use crate::mime::{MediaType, OCTET_STREAM};
use crate::parser::ParseContext;

/// Window read for a regular expression (Java: "8K buffer should cope with
/// most regex patterns").
const REGEX_WINDOW: usize = 8 * 1024;

/// Detection by magic bytes: a (masked) byte pattern, or a regular
/// expression over the ISO-8859-1 decoded bytes, at an offset or anywhere
/// in an offset range near the start of the stream. Immutable and shared.
#[derive(Debug)]
pub struct MagicDetector {
    media_type: MediaType,
    /// Length of the comparison window.
    length: usize,
    /// The pattern, already masked.
    pattern: Vec<u8>,
    /// Length of the pattern (for a regex, not the window length).
    pattern_length: usize,
    is_regex: bool,
    is_string_ignore_case: bool,
    mask: Vec<u8>,
    offset_range_begin: usize,
    /// The last offset (inclusive) at which a window starts.
    offset_range_end: usize,
    compiled_pattern: Option<Latin1Regex>,
    /// Which raw first bytes can begin a match (Java builds it lazily).
    first_byte_matches: [bool; 256],
}

/// Java's signed `byte` widened to `int`.
fn sbyte(b: u8) -> i32 {
    i32::from(b as i8)
}

impl MagicDetector {
    /// The exact `pattern` at the start of the stream.
    pub fn new(media_type: MediaType, pattern: &[u8]) -> Self {
        Self::at_offset(media_type, pattern, 0)
    }

    /// The exact `pattern` at `offset`.
    pub fn at_offset(media_type: MediaType, pattern: &[u8], offset: i32) -> Self {
        Self::with_mask(media_type, pattern, None, offset, offset)
    }

    /// A masked byte pattern anywhere in `[begin, end]` (never a regex).
    pub fn with_mask(
        media_type: MediaType,
        pattern: &[u8],
        mask: Option<&[u8]>,
        offset_range_begin: i32,
        offset_range_end: i32,
    ) -> Self {
        Self::with_regex(
            media_type,
            pattern,
            mask,
            false,
            offset_range_begin,
            offset_range_end,
        )
    }

    pub fn with_regex(
        media_type: MediaType,
        pattern: &[u8],
        mask: Option<&[u8]>,
        is_regex: bool,
        offset_range_begin: i32,
        offset_range_end: i32,
    ) -> Self {
        Self::with_options(
            media_type,
            pattern,
            mask,
            is_regex,
            false,
            offset_range_begin,
            offset_range_end,
        )
    }

    /// Panics (Java `IllegalArgumentException`) on an invalid offset range,
    /// and (Java `PatternSyntaxException`) on a malformed regex: the pattern
    /// is compiled here, not per match.
    pub fn with_options(
        media_type: MediaType,
        pattern: &[u8],
        mask: Option<&[u8]>,
        is_regex: bool,
        is_string_ignore_case: bool,
        offset_range_begin: i32,
        offset_range_end: i32,
    ) -> Self {
        if offset_range_begin < 0 || offset_range_end < offset_range_begin {
            panic!("Invalid offset range: [{offset_range_begin},{offset_range_end}]");
        }
        let pattern_length = pattern.len().max(mask.map_or(0, <[u8]>::len));
        let length = if is_regex {
            REGEX_WINDOW
        } else {
            pattern_length
        };
        let mut full_mask = vec![0u8; pattern_length];
        let mut masked = vec![0u8; pattern_length];
        for i in 0..pattern_length {
            full_mask[i] = mask.and_then(|m| m.get(i)).copied().unwrap_or(0xFF);
            masked[i] = pattern.get(i).map_or(0, |p| p & full_mask[i]);
        }
        let compiled_pattern = is_regex.then(|| {
            let flags = if is_string_ignore_case {
                CASE_INSENSITIVE
            } else {
                0
            };
            Latin1Regex::compile(&String::from_utf8_lossy(&masked), flags)
                .unwrap_or_else(|e| panic!("{e}"))
        });
        let mut detector = MagicDetector {
            media_type,
            length,
            pattern: masked,
            pattern_length,
            is_regex,
            is_string_ignore_case,
            mask: full_mask,
            offset_range_begin: offset_range_begin as usize,
            offset_range_end: offset_range_end as usize,
            compiled_pattern,
            first_byte_matches: [false; 256],
        };
        if !is_regex && pattern_length > 0 {
            for b in 0..=255u8 {
                detector.first_byte_matches[usize::from(b)] =
                    detector.fold(sbyte(b) & sbyte(detector.mask[0])) == sbyte(detector.pattern[0]);
            }
        }
        detector
    }

    /// `MagicDetector.parse(mediaType, type, offset, value, mask)`: a magic
    /// from `tika-mimetypes.xml` attributes. Malformed numbers panic with
    /// Java's `NumberFormatException` message; an unknown `type_` or a
    /// missing `value` panics like Java's null pattern.
    pub fn parse(
        media_type: MediaType,
        type_: &str,
        offset: Option<&str>,
        value: Option<&str>,
        mask: Option<&str>,
    ) -> Self {
        let int = |s: &str| lang::parse_int(s, 10).unwrap_or_else(|e| panic!("{e}"));
        let (start, end) = match offset {
            None => (0, 0),
            Some(o) => match o.find(':') {
                None => {
                    let s = int(o);
                    (s, s)
                }
                Some(colon) => (int(&o[..colon]), int(&o[colon + 1..])),
            },
        };
        let pattern =
            decode_value(value, type_).unwrap_or_else(|| panic!("Magic match pattern is null"));
        let mask = mask.and_then(|m| decode_value(Some(m), type_));
        Self::with_options(
            media_type,
            &pattern,
            mask.as_deref(),
            type_ == "regex",
            type_ == "stringignorecase",
            start,
            end,
        )
    }

    /// `getLength()`: the pattern length.
    pub fn get_length(&self) -> usize {
        self.pattern_length
    }

    /// Whether `data` (the start of a document) matches. Java also accepts
    /// `null` (`false`).
    pub fn matches(&self, data: &[u8]) -> bool {
        let begin = self.offset_range_begin;
        if !self.is_regex {
            if data.len() < begin + self.length {
                return false;
            }
            let max_offset = self.offset_range_end.min(data.len() - self.length);
            self.matches_buffer(data, begin, max_offset)
        } else {
            if data.len() <= begin {
                return false;
            }
            let max_offset = self.offset_range_end.min(data.len() - 1);
            self.matches_buffer(data, begin, max_offset)
        }
    }

    /// Java `Character.toLowerCase` on a masked signed byte: only ASCII
    /// capitals change (negative values are not code points).
    fn fold(&self, masked: i32) -> i32 {
        if self.is_string_ignore_case && (0x41..=0x5A).contains(&masked) {
            masked + 0x20
        } else {
            masked
        }
    }

    /// Whether the pattern matches at a start position in `[start, end]`.
    fn matches_buffer(&self, buffer: &[u8], start: usize, end: usize) -> bool {
        if let Some(regex) = &self.compiled_pattern {
            let range = end as isize - start as isize;
            let available = buffer.len() as isize - start as isize;
            let buffer_len = available.min(self.length as isize + range);
            if buffer_len <= 0 {
                return false;
            }
            let text = Latin1Text::new(&buffer[start..start + buffer_len as usize]);
            for i in 0..=range.max(-1) {
                let i = i as usize;
                let region_end = (self.length + i).min(text.len());
                if i < region_end && regex.looking_at(&text, i, region_end) {
                    return true;
                }
            }
            return false;
        }
        if self.length == 0 {
            // degenerate empty pattern: Java keeps the old loop's outcome
            return start <= end && start <= buffer.len();
        }
        let mut i = start;
        while i <= end {
            if i + self.length > buffer.len() {
                break;
            }
            if self.first_byte_matches[usize::from(buffer[i])]
                && (1..self.length).all(|j| {
                    self.fold(sbyte(buffer[i + j]) & sbyte(self.mask[j])) == sbyte(self.pattern[j])
                })
            {
                return true;
            }
            i += 1;
        }
        false
    }

    fn detect_marked(&self, tis: &mut TikaInputStream) -> io::Result<MediaType> {
        let begin = self.offset_range_begin;
        let end = self.offset_range_end;
        let mut offset = 0usize;
        // skip to the window, using skip() or read()
        while offset < begin {
            let n = tis.skip((begin - offset) as i64)?;
            if n > 0 {
                offset += n as usize;
            } else if tis.read_byte()?.is_some() {
                offset += 1;
            } else {
                return Ok(OCTET_STREAM.clone());
            }
        }
        // fill the comparison window
        let mut buffer = vec![0u8; self.length + (end - begin)];
        let mut n = java_read(tis, &mut buffer)?;
        if n > 0 {
            offset += n as usize;
        }
        while n != -1 && offset < end + self.length {
            let buffer_offset = offset - begin;
            n = java_read(tis, &mut buffer[buffer_offset..])?;
            // a short read is not EOF (see testDetectStreamReadProblems)
            if n > 0 {
                offset += n as usize;
            }
        }
        if !self.is_regex && offset < begin + self.length {
            return Ok(OCTET_STREAM.clone());
        }
        if self.matches_buffer(&buffer, 0, end - begin) {
            return Ok(self.media_type.clone());
        }
        Ok(OCTET_STREAM.clone())
    }
}

/// `InputStream.read(byte[])`: `-1` at EOF, `0` only for an empty buffer.
fn java_read(tis: &mut TikaInputStream, buffer: &mut [u8]) -> io::Result<isize> {
    if buffer.is_empty() {
        return Ok(0);
    }
    let n = tis.read(buffer)?;
    Ok(if n == 0 { -1 } else { n as isize })
}

impl Detector for MagicDetector {
    /// `metadata` and `context` are unused.
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        _metadata: &mut Metadata,
        _context: &ParseContext,
    ) -> io::Result<MediaType> {
        let Some(tis) = tis else {
            return Ok(OCTET_STREAM.clone());
        };
        tis.mark(self.offset_range_end + self.length);
        let result = self.detect_marked(tis);
        // Java: finally { tis.reset(); } -- a failing reset wins
        tis.reset()?;
        result
    }
}

/// Java `toString`: unique per rule, since rules get compared.
impl fmt::Display for MagicDetector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let signed = |v: &[u8]| {
            let items: Vec<String> = v.iter().map(|&b| sbyte(b).to_string()).collect();
            format!("[{}]", items.join(", "))
        };
        write!(
            f,
            "Magic Detection for {} looking for {} bytes = {} mask = {}",
            self.media_type,
            self.pattern.len(),
            signed(&self.pattern),
            signed(&self.mask)
        )
    }
}

/// `decodeValue`: the bytes of a magic `value` (or `mask`) of `type_`;
/// `None` for an unknown type or a missing value.
fn decode_value(value: Option<&str>, type_: &str) -> Option<Vec<u8>> {
    let value = value?;
    let (tmp, radix) = match value.strip_prefix("0x") {
        Some(hex) => (hex, 16),
        None => (value, 8),
    };
    let int = || lang::parse_int(tmp, radix).unwrap_or_else(|e| panic!("{e}"));
    let long = || lang::parse_long(tmp, radix).unwrap_or_else(|e| panic!("{e}"));
    Some(match type_ {
        "string" | "regex" | "unicodeLE" | "unicodeBE" => decode_string(value, type_),
        // Java: value.toLowerCase(Locale.ROOT)
        "stringignorecase" => decode_string(&value.to_lowercase(), type_),
        "byte" => tmp.as_bytes().to_vec(),
        "host16" | "little16" => {
            let i = int();
            vec![i as u8, (i >> 8) as u8]
        }
        "big16" => {
            let i = int();
            vec![(i >> 8) as u8, i as u8]
        }
        "host32" | "little32" => {
            let i = long();
            vec![i as u8, (i >> 8) as u8, (i >> 16) as u8, (i >> 24) as u8]
        }
        "big32" => {
            let i = long();
            vec![(i >> 24) as u8, (i >> 16) as u8, (i >> 8) as u8, i as u8]
        }
        _ => return None,
    })
}

/// `decodeString`: escapes resolved over UTF-16 units, as Java does, then
/// units to bytes for `type_`.
fn decode_string(value: &str, type_: &str) -> Vec<u8> {
    let v: Vec<u16> = value.encode_utf16().collect();
    let char_at = |i: usize| -> u16 {
        *v.get(i)
            .unwrap_or_else(|| panic!("Index {i} out of bounds for length {}", v.len()))
    };
    let substring = |b: usize, e: usize| -> String {
        if e > v.len() || b > e {
            panic!("begin {b}, end {e}, length {}", v.len());
        }
        String::from_utf16_lossy(&v[b..e])
    };
    let hex = |s: String| lang::parse_int(&s, 16).unwrap_or_else(|e| panic!("{e}"));
    if value.starts_with("0x") {
        return (0..(v.len() - 2) / 2)
            .map(|i| hex(substring(2 + i * 2, 4 + i * 2)) as u8)
            .collect();
    }
    let mut decoded: Vec<u16> = Vec::with_capacity(v.len());
    let mut i = 0;
    while i < v.len() {
        if v[i] == u16::from(b'\\') {
            let next = char_at(i + 1);
            match u8::try_from(next).ok() {
                Some(b'\\') => {
                    decoded.push(u16::from(b'\\'));
                    i += 1;
                }
                Some(b'x') => {
                    // CharArrayWriter.write(int) keeps the low 16 bits
                    decoded.push(hex(substring(i + 2, i + 4)) as u16);
                    i += 3;
                }
                Some(b'r') => {
                    decoded.push(u16::from(b'\r'));
                    i += 1;
                }
                Some(b'n') => {
                    decoded.push(u16::from(b'\n'));
                    i += 1;
                }
                Some(b't') => {
                    decoded.push(u16::from(b'\t'));
                    i += 1;
                }
                _ if !lang::is_digit(u32::from(next)) => {
                    // e.g. "\ ": the char itself
                    decoded.push(next);
                    i += 1;
                }
                _ => {
                    let mut j = i + 1;
                    while j < i + 4 && j < v.len() && lang::is_digit(u32::from(v[j])) {
                        j += 1;
                    }
                    // Short.decode("0" + digits) is octal; byteValue() is
                    // signed, and write(int) sign-extends it into the char
                    let octal =
                        lang::parse_int(&substring(i + 1, j), 8).unwrap_or_else(|e| panic!("{e}"));
                    decoded.push(i16::from(octal as i8) as u16);
                    i = j - 1;
                }
            }
        } else {
            decoded.push(v[i]);
        }
        i += 1;
    }
    match type_ {
        "unicodeLE" => decoded
            .iter()
            .flat_map(|&c| [c as u8, (c >> 8) as u8])
            .collect(),
        "unicodeBE" => decoded
            .iter()
            .flat_map(|&c| [(c >> 8) as u8, c as u8])
            .collect(),
        // copy with truncation
        _ => decoded.iter().map(|&c| c as u8).collect(),
    }
}
