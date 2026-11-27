// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.TeeContentHandler`.

use std::fmt;
use std::sync::Arc;

use crate::sax::{Attributes, ContentHandler, Locator, SaxResult};

/// Sends every event to each handler in turn; the first error stops the
/// event there and is returned.
pub struct TeeContentHandler<'a> {
    handlers: Vec<Box<dyn ContentHandler + 'a>>,
}

impl fmt::Debug for TeeContentHandler<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TeeContentHandler")
            .field("handlers", &self.handlers.len())
            .finish()
    }
}

impl<'a> TeeContentHandler<'a> {
    pub fn new(handlers: Vec<Box<dyn ContentHandler + 'a>>) -> Self {
        TeeContentHandler { handlers }
    }

    /// The handlers, to read their output after the parse.
    pub fn handlers(&self) -> &[Box<dyn ContentHandler + 'a>] {
        &self.handlers
    }

    fn each(&mut self, mut f: impl FnMut(&mut dyn ContentHandler) -> SaxResult) -> SaxResult {
        self.handlers.iter_mut().try_for_each(|h| f(&mut **h))
    }
}

impl ContentHandler for TeeContentHandler<'_> {
    fn set_document_locator(&mut self, locator: Arc<dyn Locator>) {
        for h in &mut self.handlers {
            h.set_document_locator(Arc::clone(&locator));
        }
    }
    fn start_document(&mut self) -> SaxResult {
        self.each(|h| h.start_document())
    }
    fn end_document(&mut self) -> SaxResult {
        self.each(|h| h.end_document())
    }
    fn start_prefix_mapping(&mut self, prefix: &str, uri: &str) -> SaxResult {
        self.each(|h| h.start_prefix_mapping(prefix, uri))
    }
    fn end_prefix_mapping(&mut self, prefix: &str) -> SaxResult {
        self.each(|h| h.end_prefix_mapping(prefix))
    }
    fn start_element(&mut self, uri: &str, local: &str, q: &str, atts: &Attributes) -> SaxResult {
        self.each(|h| h.start_element(uri, local, q, atts))
    }
    fn end_element(&mut self, uri: &str, local: &str, q: &str) -> SaxResult {
        self.each(|h| h.end_element(uri, local, q))
    }
    fn characters(&mut self, ch: &str) -> SaxResult {
        self.each(|h| h.characters(ch))
    }
    fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
        self.each(|h| h.ignorable_whitespace(ch))
    }
    fn processing_instruction(&mut self, target: &str, data: &str) -> SaxResult {
        self.each(|h| h.processing_instruction(target, data))
    }
    fn skipped_entity(&mut self, name: &str) -> SaxResult {
        self.each(|h| h.skipped_entity(name))
    }
}
