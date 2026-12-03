// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.strings.Latin1StringsParser`.

use std::collections::BTreeSet;
use std::io::Read;

use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::mime::{MediaType, OCTET_STREAM};
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{ContentHandler, XhtmlContentHandler};

/// `BUF_SIZE`: the size of the internal buffers.
const BUF_SIZE: usize = 64 * 1024;

/// `isChar`: the valid ISO-8859-1 characters (`0x20..=0x7E`,
/// `0xC0..=0xFE`, tab, LF, CR).
fn is_char(c: u8) -> bool {
    matches!(c, 0x20..=0x7E | 0xC0..=0xFE | 0x0A | 0x0D | 0x09)
}

/// `Latin1StringsParser`: a best-effort extraction of Latin-1 strings
/// encoded as ISO-8859-1, UTF-8 or UTF-16 from any bytes
/// (`application/octet-stream`). Not registered (`spi = false`).
#[derive(Debug, Clone)]
pub struct Latin1StringsParser {
    min_size: usize,
}

impl Default for Latin1StringsParser {
    fn default() -> Self {
        Latin1StringsParser { min_size: 4 }
    }
}

impl Latin1StringsParser {
    /// `new Latin1StringsParser()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `getMinSize`: the minimum size of a sequence to extract.
    pub fn get_min_size(&self) -> usize {
        self.min_size
    }

    /// `setMinSize`. As in Java, [`parse`](Parser::parse) runs on a new
    /// instance, so it always uses the default 4.
    pub fn set_min_size(&mut self, min_size: usize) {
        self.min_size = min_size;
    }
}

impl Parser for Latin1StringsParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        [OCTET_STREAM.clone()].into_iter().collect()
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        // Java: "Creates a new instance because the object is not
        // immutable" -- the configured min size is not used
        let min_size = Latin1StringsParser::new().min_size;
        let mut xhtml = XhtmlContentHandler::with_context(handler, metadata, Some(context));
        xhtml.start_document()?;
        let mut state = State {
            min_size,
            output: vec![0; BUF_SIZE],
            tmp_pos: 0,
            out_pos: 0,
        };
        let mut input = vec![0u8; BUF_SIZE];
        loop {
            // fill the buffer, as Java's `read` loop; a short buffer is the
            // end of the stream
            let mut in_size = 0;
            let mut eof = false;
            while in_size < BUF_SIZE {
                let n = tis.read(&mut input[in_size..])?;
                if n == 0 {
                    eof = true;
                    break;
                }
                in_size += n;
            }
            let mut in_pos = 0;
            while in_pos < in_size {
                let mut c = input[in_pos];
                in_pos += 1;
                let mut utf8 = false;
                if c == 0xC3 || c == 0xC2 {
                    // a possible UTF-8 encoded char; at the buffer's end the
                    // next byte comes from the stream (-1, i.e. 0xFF, at
                    // its end)
                    let next = if in_pos < in_size {
                        in_pos += 1;
                        input[in_pos - 1]
                    } else {
                        read_byte(tis)?
                    };
                    let range = if c == 0xC3 { 0x80..=0xBF } else { 0xA0..=0xBF };
                    if range.contains(&next) {
                        utf8 = true;
                        state.push(if c == 0xC3 {
                            next.wrapping_add(0x40)
                        } else {
                            next
                        });
                    } else {
                        state.push(c);
                        c = next;
                    }
                    if state.tmp_pos == BUF_SIZE {
                        state.flush(&mut xhtml)?;
                    }
                }
                if utf8 {
                    continue;
                }
                if is_char(c) {
                    state.push(c);
                    if state.tmp_pos == BUF_SIZE {
                        state.flush(&mut xhtml)?;
                    }
                    continue;
                }
                // an invalid char ends a string; a zero does only when a
                // valid char is 2 positions before or ahead (it then marks
                // a switch between ISO-8859-1 and UTF-16)
                if c != 0
                    || (in_pos >= 3 && is_char(input[in_pos - 3]))
                    || (in_pos + 1 < in_size && is_char(input[in_pos + 1]))
                {
                    if state.tmp_pos - state.out_pos >= state.min_size {
                        state.push(0x0A);
                        state.out_pos = state.tmp_pos;
                        if state.tmp_pos == BUF_SIZE {
                            state.flush(&mut xhtml)?;
                        }
                    } else {
                        state.tmp_pos = state.out_pos;
                    }
                }
            }
            if eof {
                break;
            }
        }
        if state.tmp_pos - state.out_pos >= state.min_size {
            state.push(0x0A);
            state.out_pos = state.tmp_pos;
        }
        xhtml.characters_str(decode(&state.output[..state.out_pos]).as_str())?;
        xhtml.end_document()
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.strings.Latin1StringsParser"
    }
}

/// `tis.read()` as a byte: `(byte) -1` at the end.
fn read_byte(tis: &mut TikaInputStream) -> Result<u8, TikaError> {
    let mut b = [0u8];
    Ok(if tis.read(&mut b)? == 0 { 0xFF } else { b[0] })
}

/// `new String(bytes, "windows-1252")`: the output holds only bytes
/// `0x09`, `0x0A`, `0x0D`, `0x20..=0x7E` and `0xA0..=0xFF`, where
/// windows-1252 is ISO-8859-1.
fn decode(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

/// The output buffer and its positions.
struct State {
    min_size: usize,
    output: Vec<u8>,
    /// `tmpPos`: the end of what is written
    tmp_pos: usize,
    /// `outPos`: the end of what is accepted
    out_pos: usize,
}

impl State {
    fn push(&mut self, b: u8) {
        self.output[self.tmp_pos] = b;
        self.tmp_pos += 1;
    }

    /// `flushBuffer`: writes what is accepted and keeps the rest.
    fn flush(&mut self, xhtml: &mut XhtmlContentHandler<'_, '_>) -> Result<(), TikaError> {
        if self.tmp_pos - self.out_pos >= self.min_size {
            self.out_pos = self.tmp_pos - self.min_size;
        }
        xhtml.characters_str(decode(&self.output[..self.out_pos]).as_str())?;
        self.output.copy_within(self.out_pos..self.tmp_pos, 0);
        self.tmp_pos -= self.out_pos;
        self.out_pos = 0;
        Ok(())
    }
}
