// SPDX-License-Identifier: Apache-2.0

//! Port of `charsetdetector.PreScanner`: the WHATWG prescan over the
//! leading bytes.

use std::sync::LazyLock;

use tika_core::java::nio::charset::Charset;
use tika_core::java::regex::JavaRegex;

use super::charset_detection_result::CharsetDetectionResult;
use super::meta_processor::MetaProcessor;

static CHARSET_PATTERN: LazyLock<JavaRegex> = LazyLock::new(|| {
    JavaRegex::new(r#"charset\s*=\s*(["']?)([^"'\s;]+)\1"#).expect("valid pattern")
});

const COMMENT_START: &[u8] = b"<!--";
const COMMENT_END: &[u8] = b"-->";
const META_TAG_START: &[u8] = b"<meta";

fn is_quote(b: u8) -> bool {
    matches!(b, b'"' | b'\'')
}

fn is_whitespace(b: u8) -> bool {
    matches!(b, 0x09 | 0x0A | 0x0C | 0x0D | 0x20)
}

fn is_space_or_tag_end(b: u8) -> bool {
    is_whitespace(b) || b == b'>'
}

fn is_space_or_slash(b: u8) -> bool {
    is_whitespace(b) || b == b'/'
}

fn is_special_tag(b: u8) -> bool {
    matches!(b, b'!' | b'/' | b'?')
}

/// `(char) b` of a signed byte: 0x80 and up become U+FF80..U+FFFF.
fn byte_char(b: u8) -> char {
    if b < 0x80 {
        char::from(b)
    } else {
        char::from_u32(0xFF00 | u32::from(b)).expect("BMP, not a surrogate")
    }
}

/// `getEncodingFromMeta(attributeValue)`: the charset a `content`
/// attribute names.
pub(crate) fn get_encoding_from_meta(attribute_value: &str) -> Option<&str> {
    CHARSET_PATTERN
        .find(attribute_value)
        .and_then(|m| m.group(2))
}

/// The end of the input, or a read failing: Java's `IOException`, which
/// ends the scan.
struct Eof;

type Scan<T> = Result<T, Eof>;

/// Java scans a `BufferedInputStream` with `mark`/`reset`; here the bytes
/// are read up front (the detector reads at most its mark limit) and a
/// mark is a position.
pub(crate) struct PreScanner<'a> {
    bytes: &'a [u8],
    pos: usize,
    mark: usize,
    detected_charset: CharsetDetectionResult,
}

impl<'a> PreScanner<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        PreScanner {
            bytes,
            pos: 0,
            mark: 0,
            detected_charset: CharsetDetectionResult::not_found(),
        }
    }

    /// `scan()`: the declared charset; `None` when there is none or it is
    /// not a known one.
    pub(crate) fn scan(&mut self) -> Option<Charset> {
        while self.process_at_least_one_byte() {
            if self.detected_charset.is_found() {
                return self.detected_charset.get_charset();
            }
        }
        None
    }

    fn process_at_least_one_byte(&mut self) -> bool {
        let mut step = || -> Scan<bool> {
            Ok(self.process_comment()?
                || self.process_meta()?
                || self.process_tag()?
                || self.process_special_tag()?
                || self.process_any())
        };
        step().unwrap_or(false)
    }

    /// `stream.read()`: `None` at the end.
    fn raw_read(&mut self) -> Option<u8> {
        let b = self.bytes.get(self.pos).copied();
        if b.is_some() {
            self.pos += 1;
        }
        b
    }

    /// `read()`: fails at the end.
    fn read(&mut self) -> Scan<u8> {
        self.raw_read().ok_or(Eof)
    }

    fn mark(&mut self) {
        self.mark = self.pos;
    }

    fn reset(&mut self) {
        self.pos = self.mark;
    }

    fn peek(&mut self) -> Scan<u8> {
        self.mark();
        let b = self.read()?;
        self.reset();
        Ok(b)
    }

    fn process_any(&mut self) -> bool {
        self.raw_read().is_some()
    }

    fn process_tag(&mut self) -> Scan<bool> {
        self.mark();
        if self.read()? == b'<' {
            let mut read = self.raw_read();
            if read == Some(b'/') {
                read = self.raw_read();
            }
            if read.is_some_and(|b| b.is_ascii_alphabetic()) {
                loop {
                    self.mark();
                    if is_space_or_tag_end(self.read()?) {
                        break;
                    }
                }
                self.reset();
                while self.get_attribute()?.is_some() {}
                return Ok(true);
            }
        }
        self.reset();
        Ok(false)
    }

    fn process_special_tag(&mut self) -> Scan<bool> {
        self.mark();
        if self.read()? == b'<' && is_special_tag(self.read()?) {
            self.skip_until(b">")?;
            return Ok(true);
        }
        self.reset();
        Ok(false)
    }

    fn process_meta(&mut self) -> Scan<bool> {
        self.mark();
        if self.read_case_insensitive(META_TAG_START)? && is_space_or_slash(self.read()?) {
            let mut meta = MetaProcessor::new();
            while let Some((name, value)) = self.get_attribute()? {
                meta.process_attribute(&name, &value);
            }
            meta.update_detected_charset(&mut self.detected_charset);
            return Ok(true);
        }
        self.reset();
        Ok(false)
    }

    fn get_attribute(&mut self) -> Scan<Option<(String, String)>> {
        let Some(name) = self.get_attribute_name()? else {
            return Ok(None);
        };
        if !self.expect(b"=")? {
            return Ok(Some((name, String::new())));
        }
        self.skip_all(is_whitespace)?;
        let value = self.get_attribute_value()?;
        Ok(Some((name, value)))
    }

    fn get_attribute_name(&mut self) -> Scan<Option<String>> {
        self.skip_all(is_space_or_slash)?;
        if self.expect(b">")? {
            return Ok(None);
        }
        let mut name = String::new();
        while !(self.peek()? == b'=' && !name.is_empty())
            && !(self.peek()? == b'>' || self.peek()? == b'/')
            && !self.skip_all(is_whitespace)?
        {
            name.push(byte_char(self.get_lower_case_char()?));
        }
        Ok(Some(name))
    }

    fn get_attribute_value(&mut self) -> Scan<String> {
        let mut value = String::new();
        self.mark();
        let quote = self.read()?;
        if is_quote(quote) {
            loop {
                let b = self.get_lower_case_char()?;
                if b == quote {
                    break;
                }
                value.push(byte_char(b));
            }
        } else {
            self.reset();
            loop {
                let b = self.get_lower_case_char()?;
                if is_space_or_tag_end(b) {
                    break;
                }
                value.push(byte_char(b));
                self.mark();
            }
            // unread the space or tag end
            self.reset();
        }
        Ok(value)
    }

    fn skip_all(&mut self, set: fn(u8) -> bool) -> Scan<bool> {
        let mut skipped = false;
        self.mark();
        while set(self.read()?) {
            skipped = true;
            self.mark();
        }
        self.reset();
        Ok(skipped)
    }

    fn get_lower_case_char(&mut self) -> Scan<u8> {
        Ok(self.read()?.to_ascii_lowercase())
    }

    fn process_comment(&mut self) -> Scan<bool> {
        if !self.expect(COMMENT_START)? {
            return Ok(false);
        }
        if !self.expect(b">")? {
            self.skip_until(COMMENT_END)?;
        }
        Ok(true)
    }

    fn expect(&mut self, expected: &[u8]) -> Scan<bool> {
        self.mark();
        for &b in expected {
            if self.read()? != b {
                self.reset();
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn skip_until(&mut self, expected: &[u8]) -> Scan<()> {
        while !self.expect(expected)? {
            if self.raw_read().is_none() {
                return Ok(());
            }
        }
        Ok(())
    }

    fn read_case_insensitive(&mut self, bs: &[u8]) -> Scan<bool> {
        for &b in bs {
            if self.get_lower_case_char()? != b {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
