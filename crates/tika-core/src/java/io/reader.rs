// SPDX-License-Identifier: Apache-2.0

//! `java.io.Reader` and `InputStreamReader`.

use std::io::{self, Read};

use crate::java::nio::charset::Charset;
use crate::java::nio::decoder::CharsetDecoder;

/// `java.io.Reader`: a source of text.
pub trait Reader {
    /// `read(char[] cbuf)`: appends at most `max` chars to `out` and
    /// returns how many; `0` is Java's `-1`, the end of the text. Blocks
    /// until at least one char is read or the end is reached.
    fn read_chars(&mut self, out: &mut String, max: usize) -> io::Result<usize>;

    /// `IOUtils.toString(reader)`: the rest of the text.
    fn read_to_string(&mut self) -> io::Result<String> {
        let mut out = String::new();
        while self.read_chars(&mut out, 8192)? > 0 {}
        Ok(out)
    }
}

/// `StreamDecoder`'s byte buffer size.
const BYTE_BUFFER_SIZE: usize = 8192;

/// `new InputStreamReader(in, charset)`: bad input becomes U+FFFD.
pub struct InputStreamReader<R: Read> {
    input: R,
    decoder: CharsetDecoder,
    /// decoded but not yet returned
    text: String,
    /// the byte offset of the unreturned text in `text`
    pos: usize,
    eof: bool,
}

impl<R: Read> std::fmt::Debug for InputStreamReader<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InputStreamReader")
            .field("charset", &self.decoder.charset())
            .finish_non_exhaustive()
    }
}

impl<R: Read> InputStreamReader<R> {
    /// `None` when `charset` has no ported decoder.
    pub fn new(input: R, charset: Charset) -> Option<Self> {
        Some(InputStreamReader {
            input,
            decoder: charset.new_decoder()?,
            text: String::new(),
            pos: 0,
            eof: false,
        })
    }

    /// `getEncoding()`'s charset.
    pub fn charset(&self) -> Charset {
        self.decoder.charset()
    }

    /// Decodes until there is unreturned text or the input ends.
    fn fill(&mut self) -> io::Result<()> {
        let mut buf = [0u8; BYTE_BUFFER_SIZE];
        while self.pos >= self.text.len() && !self.eof {
            self.text.clear();
            self.pos = 0;
            let n = loop {
                match self.input.read(&mut buf) {
                    Ok(n) => break n,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e),
                }
            };
            if n == 0 {
                self.eof = true;
                self.decoder.decode(&[], true, &mut self.text);
            } else {
                self.decoder.decode(&buf[..n], false, &mut self.text);
            }
        }
        Ok(())
    }

    /// The next char without consuming it (`mark(1)`, `read()`, `reset()`).
    pub fn peek_char(&mut self) -> io::Result<Option<char>> {
        self.fill()?;
        Ok(self.text[self.pos..].chars().next())
    }

    /// Consumes the next char (`read()`).
    pub fn next_char(&mut self) -> io::Result<Option<char>> {
        let c = self.peek_char()?;
        if let Some(c) = c {
            self.pos += c.len_utf8();
        }
        Ok(c)
    }

    /// The underlying stream.
    pub fn into_inner(self) -> R {
        self.input
    }
}

impl<R: Read> Reader for InputStreamReader<R> {
    fn read_chars(&mut self, out: &mut String, max: usize) -> io::Result<usize> {
        if max == 0 {
            return Ok(0);
        }
        self.fill()?;
        let rest = &self.text[self.pos..];
        let end = rest.char_indices().nth(max).map_or(rest.len(), |(i, _)| i);
        out.push_str(&rest[..end]);
        self.pos += end;
        Ok(rest[..end].chars().count())
    }
}
