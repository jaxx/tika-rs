// SPDX-License-Identifier: Apache-2.0

//! `java.io.Writer` and the writers Tika's handlers use: `StringWriter` and
//! `OutputStreamWriter`.

use std::io;

/// `java.io.Writer`: a character sink.
pub trait Writer {
    fn write_str(&mut self, s: &str) -> io::Result<()>;

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }

    /// `toString()` where it means something: a `StringWriter`'s content.
    /// `None` for writers whose Java `toString` is `Object`'s.
    fn content(&self) -> Option<String> {
        None
    }
}

impl<W: Writer + ?Sized> Writer for &mut W {
    fn write_str(&mut self, s: &str) -> io::Result<()> {
        (**self).write_str(s)
    }
    fn flush(&mut self) -> io::Result<()> {
        (**self).flush()
    }
    fn content(&self) -> Option<String> {
        (**self).content()
    }
}

impl<W: Writer + ?Sized> Writer for Box<W> {
    fn write_str(&mut self, s: &str) -> io::Result<()> {
        (**self).write_str(s)
    }
    fn flush(&mut self) -> io::Result<()> {
        (**self).flush()
    }
    fn content(&self) -> Option<String> {
        (**self).content()
    }
}

/// `java.io.StringWriter`.
#[derive(Debug, Default, Clone)]
pub struct StringWriter(String);

impl StringWriter {
    pub fn new() -> Self {
        StringWriter(String::new())
    }

    /// `getBuffer().toString()`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Writer for StringWriter {
    fn write_str(&mut self, s: &str) -> io::Result<()> {
        self.0.push_str(s);
        Ok(())
    }

    fn content(&self) -> Option<String> {
        Some(self.0.clone())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Charset {
    Utf8,
    /// `UTF-16`: big-endian with a byte-order mark.
    Utf16,
    Utf16Be,
    Utf16Le,
    Ascii,
    Latin1,
}

impl Charset {
    /// `Charset.forName` for the charsets this writer supports (canonical
    /// names and the JDK's aliases, case-insensitive).
    fn for_name(name: &str) -> Option<Charset> {
        let n = name.to_ascii_lowercase();
        Some(match n.as_str() {
            "utf-8" | "utf8" | "unicode-1-1-utf-8" => Charset::Utf8,
            "utf-16" | "utf_16" | "utf16" | "unicode" => Charset::Utf16,
            "utf-16be" | "utf_16be" | "iso-10646-ucs-2" | "x-utf-16be" | "unicodebigunmarked" => {
                Charset::Utf16Be
            }
            "utf-16le" | "utf_16le" | "x-utf-16le" | "unicodelittleunmarked" => Charset::Utf16Le,
            "us-ascii" | "ascii" | "iso646-us" | "iso_646.irv:1991" | "us" | "ascii7" | "646"
            | "cp367" | "csascii" | "default" | "ibm367" | "iso-ir-6" | "iso_646.irv:1983" => {
                Charset::Ascii
            }
            "iso-8859-1" | "iso8859_1" | "iso_8859_1" | "iso8859-1" | "latin1" | "l1"
            | "iso_8859-1" | "iso_8859-1:1987" | "iso-ir-100" | "cp819" | "ibm819" | "ibm-819"
            | "csisolatin1" | "819" | "8859_1" => Charset::Latin1,
            _ => return None,
        })
    }
}

/// `StreamEncoder`'s byte buffer.
const BUFFER_SIZE: usize = 8192;

/// `java.io.OutputStreamWriter` for UTF-8, UTF-16 (with/without BOM,
/// either byte order), US-ASCII and ISO-8859-1; unmappable characters
/// become `?`, as Java's encoder replaces them. As Java's, the bytes are
/// buffered (8 KiB) until the buffer fills or [`flush`](Writer::flush):
/// dropped unflushed, what is buffered is lost.
pub struct OutputStreamWriter<W: io::Write> {
    out: W,
    charset: Charset,
    bom_written: bool,
    buffer: Vec<u8>,
}

impl<W: io::Write> std::fmt::Debug for OutputStreamWriter<W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OutputStreamWriter")
            .field("charset", &self.charset)
            .finish_non_exhaustive()
    }
}

impl<W: io::Write> OutputStreamWriter<W> {
    /// `new OutputStreamWriter(out, charsetName)`; another charset is
    /// Java's `UnsupportedEncodingException` (message: the name).
    pub fn new(out: W, charset_name: &str) -> io::Result<Self> {
        let charset = Charset::for_name(charset_name)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, charset_name.to_string()))?;
        Ok(OutputStreamWriter {
            out,
            charset,
            bom_written: false,
            buffer: Vec::new(),
        })
    }

    /// `new OutputStreamWriter(out, UTF_8)`.
    pub fn utf8(out: W) -> Self {
        OutputStreamWriter {
            out,
            charset: Charset::Utf8,
            bom_written: false,
            buffer: Vec::new(),
        }
    }

    /// The underlying stream.
    pub fn into_inner(self) -> W {
        self.out
    }

    /// `CharsetEncoder.canEncode(c)`.
    pub fn can_encode(&self, c: char) -> bool {
        match self.charset {
            Charset::Ascii => c.is_ascii(),
            Charset::Latin1 => u32::from(c) <= 0xFF,
            Charset::Utf8 | Charset::Utf16 | Charset::Utf16Be | Charset::Utf16Le => true,
        }
    }
}

impl<W: io::Write> Writer for OutputStreamWriter<W> {
    fn write_str(&mut self, s: &str) -> io::Result<()> {
        let bytes: Vec<u8> = match self.charset {
            Charset::Utf8 => s.as_bytes().to_vec(),
            Charset::Utf16 => {
                let mut b = Vec::with_capacity(s.len() * 2 + 2);
                if !self.bom_written && !s.is_empty() {
                    b.extend_from_slice(&[0xFE, 0xFF]);
                    self.bom_written = true;
                }
                b.extend(s.encode_utf16().flat_map(u16::to_be_bytes));
                b
            }
            Charset::Utf16Be => s.encode_utf16().flat_map(u16::to_be_bytes).collect(),
            Charset::Utf16Le => s.encode_utf16().flat_map(u16::to_le_bytes).collect(),
            Charset::Ascii => s
                .chars()
                .map(|c| if c.is_ascii() { c as u8 } else { b'?' })
                .collect(),
            Charset::Latin1 => s
                .chars()
                .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
                .collect(),
        };
        self.buffer.extend_from_slice(&bytes);
        if self.buffer.len() >= BUFFER_SIZE {
            self.out.write_all(&self.buffer)?;
            self.buffer.clear();
        }
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        if !self.buffer.is_empty() {
            self.out.write_all(&self.buffer)?;
            self.buffer.clear();
        }
        self.out.flush()
    }
}
