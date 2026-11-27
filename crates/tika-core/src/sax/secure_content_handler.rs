// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.SecureContentHandler`.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::config::OutputLimits;
use crate::error::TikaError;
use crate::io::{StreamGauge, TikaInputStream};
use crate::java::java_len;
use crate::parser::ParseContext;
use crate::sax::{Attributes, ContentHandler, SaxResult};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Zip-bomb guard: fails when the output far exceeds the input bytes read
/// (past a threshold), or when elements or package entries nest too deep.
/// Its own failures are `TikaError::SecureSax`, which
/// [`throw_if_cause_of`](Self::throw_if_cause_of) turns into a
/// `TikaException`.
///
/// Java keeps the stream; this keeps a [`StreamGauge`] on it, so the
/// parser can hold the stream itself.
pub struct SecureContentHandler<'a> {
    handler: Box<dyn ContentHandler + 'a>,
    stream: StreamGauge,
    /// Identity for `SecureSAXException.isCausedBy`.
    id: u64,
    /// Depths of the open `<div class="package-entry">` elements.
    package_entry_depths: Vec<i32>,
    character_count: i64,
    current_depth: i32,
    threshold: i64,
    ratio: i64,
    max_depth: i32,
    max_package_entry_depth: i32,
}

impl<'a> SecureContentHandler<'a> {
    /// `new SecureContentHandler(handler, stream)`: the default limits
    /// (threshold 1,000,000, ratio 1000, depth 100, package-entry depth 20).
    pub fn new(handler: impl ContentHandler + 'a, stream: &TikaInputStream) -> Self {
        SecureContentHandler {
            handler: Box::new(handler),
            stream: stream.gauge(),
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            package_entry_depths: Vec::new(),
            character_count: 0,
            current_depth: 0,
            threshold: 1_000_000,
            ratio: 1000,
            max_depth: 100,
            max_package_entry_depth: 20,
        }
    }

    /// `newInstance(handler, stream, context)`: limits from the context's
    /// [`OutputLimits`].
    pub fn new_instance(
        handler: impl ContentHandler + 'a,
        stream: &TikaInputStream,
        context: Option<&ParseContext>,
    ) -> Self {
        let mut sch = Self::new(handler, stream);
        let limits = OutputLimits::get(context);
        sch.set_output_threshold(limits.get_zip_bomb_threshold());
        sch.set_maximum_compression_ratio(limits.get_zip_bomb_ratio());
        sch.set_maximum_depth(limits.get_max_xml_depth());
        sch.set_maximum_package_entry_depth(limits.get_max_package_entry_depth());
        sch
    }

    pub fn get_output_threshold(&self) -> i64 {
        self.threshold
    }

    pub fn set_output_threshold(&mut self, threshold: i64) {
        self.threshold = threshold;
    }

    pub fn get_maximum_compression_ratio(&self) -> i64 {
        self.ratio
    }

    pub fn set_maximum_compression_ratio(&mut self, ratio: i64) {
        self.ratio = ratio;
    }

    pub fn get_maximum_depth(&self) -> i32 {
        self.max_depth
    }

    pub fn set_maximum_depth(&mut self, depth: i32) {
        self.max_depth = depth;
    }

    pub fn get_maximum_package_entry_depth(&self) -> i32 {
        self.max_package_entry_depth
    }

    pub fn set_maximum_package_entry_depth(&mut self, depth: i32) {
        self.max_package_entry_depth = depth;
    }

    /// `throwIfCauseOf(e)`: `Err("Zip bomb detected!")` when `e` is this
    /// handler's own zip-bomb error, else `e` back.
    pub fn throw_if_cause_of(&self, e: TikaError) -> Result<TikaError, TikaError> {
        match e {
            TikaError::SecureSax { owner, .. } if owner == self.id => {
                Err(TikaError::tika("Zip bomb detected!").with_source(e))
            }
            e => Ok(e),
        }
    }

    /// The decorated handler, bypassing this one's checks.
    pub(crate) fn handler_mut(&mut self) -> &mut (dyn ContentHandler + 'a) {
        &mut *self.handler
    }

    /// The decorated handler.
    pub(crate) fn handler_ref(&self) -> &(dyn ContentHandler + 'a) {
        &*self.handler
    }

    fn secure_error(&self, message: String) -> TikaError {
        TikaError::SecureSax {
            owner: self.id,
            message,
        }
    }

    /// `getByteCount(stream)`: the measured length, else the bytes read so
    /// far (a declared `Content-Length` is only a claim).
    fn get_byte_count(source: &StreamGauge) -> i64 {
        if source.has_reliable_length() {
            source.get_reliable_length()
        } else {
            source.get_position()
        }
    }

    /// `advance(length)`: count output characters (UTF-16 units).
    pub(crate) fn advance(&mut self, length: i64) -> SaxResult {
        self.character_count += length;
        self.check_compression_ratio(self.character_count, &self.stream)
    }

    /// `checkCompressionRatio(characterCount, source)`.
    pub(crate) fn check_compression_ratio(
        &self,
        character_count: i64,
        source: &StreamGauge,
    ) -> SaxResult {
        if character_count > self.threshold {
            let byte_count = Self::get_byte_count(source);
            // Java long arithmetic: the product may wrap
            if character_count > byte_count.wrapping_mul(self.ratio) {
                return Err(self.secure_error(format!(
                    "Suspected zip bomb: {byte_count} input bytes produced \
                     {character_count} output characters"
                )));
            }
        }
        Ok(())
    }
}

impl ContentHandler for SecureContentHandler<'_> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut *self.handler)
    }

    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(&*self.handler)
    }

    fn start_element(
        &mut self,
        uri: &str,
        local_name: &str,
        name: &str,
        atts: &Attributes,
    ) -> SaxResult {
        self.current_depth += 1;
        if self.current_depth >= self.max_depth {
            return Err(self.secure_error(format!(
                "Suspected zip bomb: {} levels of XML element nesting",
                self.current_depth
            )));
        }
        if name == "div" && atts.get_value_by_q_name("class") == Some("package-entry") {
            self.package_entry_depths.push(self.current_depth);
            if self.package_entry_depths.len() as i64 > i64::from(self.max_package_entry_depth) {
                return Err(self.secure_error(format!(
                    "Suspected zip bomb: {} levels of package entry nesting",
                    self.package_entry_depths.len()
                )));
            }
        }
        match self.handler.start_element(uri, local_name, name, atts) {
            Ok(()) => Ok(()),
            Err(e) => self.handle_exception(e),
        }
    }

    fn end_element(&mut self, uri: &str, local_name: &str, name: &str) -> SaxResult {
        if let Err(e) = self.handler.end_element(uri, local_name, name) {
            self.handle_exception(e)?;
        }
        if self.package_entry_depths.last() == Some(&self.current_depth) {
            self.package_entry_depths.pop();
        }
        self.current_depth -= 1;
        Ok(())
    }

    fn characters(&mut self, ch: &str) -> SaxResult {
        self.advance(java_len(ch) as i64)?;
        match self.handler.characters(ch) {
            Ok(()) => Ok(()),
            Err(e) => self.handle_exception(e),
        }
    }

    fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
        self.advance(java_len(ch) as i64)?;
        match self.handler.ignorable_whitespace(ch) {
            Ok(()) => Ok(()),
            Err(e) => self.handle_exception(e),
        }
    }
}
