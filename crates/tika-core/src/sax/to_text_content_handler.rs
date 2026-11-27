// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.ToTextContentHandler`.

use std::fmt;
use std::io;

use crate::error::TikaError;
use crate::java::io::{OutputStreamWriter, StringWriter, Writer};
use crate::sax::{Attributes, ContentHandler, SaxResult};

/// Writes the character content to a [`Writer`], skipping what is inside
/// `<style>` and `<script>` (by qualified name, any case).
pub struct ToTextContentHandler<'a> {
    writer: Box<dyn Writer + 'a>,
    style_depth: i32,
    script_depth: i32,
}

impl fmt::Debug for ToTextContentHandler<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ToTextContentHandler")
            .field("style_depth", &self.style_depth)
            .field("script_depth", &self.script_depth)
            .finish_non_exhaustive()
    }
}

impl Default for ToTextContentHandler<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> ToTextContentHandler<'a> {
    /// `new ToTextContentHandler()`: into a `StringWriter`, read back with
    /// [`as_string`](ContentHandler::as_string).
    pub fn new() -> Self {
        Self::with_writer(StringWriter::new())
    }

    /// `new ToTextContentHandler(Writer)`.
    pub fn with_writer(writer: impl Writer + 'a) -> Self {
        ToTextContentHandler {
            writer: Box::new(writer),
            style_depth: 0,
            script_depth: 0,
        }
    }

    /// `new ToTextContentHandler(OutputStream, encoding)`; an unsupported
    /// encoding is Java's `UnsupportedEncodingException`.
    pub fn with_stream(stream: impl io::Write + 'a, encoding: &str) -> io::Result<Self> {
        Ok(Self::with_writer(OutputStreamWriter::new(
            stream, encoding,
        )?))
    }

    /// Write `s` regardless of `<style>`/`<script>` depth (Java's
    /// `ToXMLContentHandler.write` reaches the writer through this class'
    /// `characters`, at depth 0 since it never counts elements).
    pub(crate) fn write_raw(&mut self, s: &str) -> SaxResult {
        self.writer
            .write_str(s)
            .map_err(|e| TikaError::sax(format!("Error writing: {s}")).with_source(e))
    }
}

fn depth_name(q_name: &str) -> String {
    // Java: qName.toUpperCase(Locale.ENGLISH)
    q_name.to_uppercase()
}

impl ContentHandler for ToTextContentHandler<'_> {
    fn characters(&mut self, ch: &str) -> SaxResult {
        if self.style_depth + self.script_depth != 0 {
            return Ok(());
        }
        self.write_raw(ch)
    }

    fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
        self.characters(ch)
    }

    fn end_document(&mut self) -> SaxResult {
        self.writer
            .flush()
            .map_err(|e| TikaError::sax("Error flushing character output").with_source(e))
    }

    fn start_element(
        &mut self,
        _uri: &str,
        _local: &str,
        q_name: &str,
        _atts: &Attributes,
    ) -> SaxResult {
        match depth_name(q_name).as_str() {
            "STYLE" => self.style_depth += 1,
            "SCRIPT" => self.script_depth += 1,
            _ => {}
        }
        Ok(())
    }

    fn end_element(&mut self, _uri: &str, _local: &str, q_name: &str) -> SaxResult {
        match depth_name(q_name).as_str() {
            "STYLE" => self.style_depth -= 1,
            "SCRIPT" => self.script_depth -= 1,
            _ => {}
        }
        Ok(())
    }

    /// The writer's content (a `StringWriter`'s text); `""` for other
    /// writers (Java prints `Object.toString()`).
    fn as_string(&self) -> String {
        self.writer.content().unwrap_or_default()
    }
}
