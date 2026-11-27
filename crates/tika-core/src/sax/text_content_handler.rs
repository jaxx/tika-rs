// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.TextContentHandler`.

use std::fmt;
use std::sync::Arc;

use crate::sax::{Attributes, ContentHandler, Locator, SaxResult};

/// Passes only the text (characters, ignorable whitespace, document start
/// and end, locator) to the delegate; drops the markup. Optionally sends a
/// space at every element start, so words in adjacent elements stay apart.
pub struct TextContentHandler<'a> {
    delegate: Box<dyn ContentHandler + 'a>,
    add_space_between_elements: bool,
}

impl fmt::Debug for TextContentHandler<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TextContentHandler")
            .field(
                "add_space_between_elements",
                &self.add_space_between_elements,
            )
            .finish_non_exhaustive()
    }
}

impl<'a> TextContentHandler<'a> {
    pub fn new(delegate: impl ContentHandler + 'a) -> Self {
        Self::with_spaces(delegate, false)
    }

    pub fn with_spaces(
        delegate: impl ContentHandler + 'a,
        add_space_between_elements: bool,
    ) -> Self {
        TextContentHandler {
            delegate: Box::new(delegate),
            add_space_between_elements,
        }
    }
}

/// Not a decorator in Java (it extends `DefaultHandler`): errors from the
/// delegate pass straight through.
impl ContentHandler for TextContentHandler<'_> {
    fn set_document_locator(&mut self, locator: Arc<dyn Locator>) {
        self.delegate.set_document_locator(locator);
    }
    fn characters(&mut self, ch: &str) -> SaxResult {
        self.delegate.characters(ch)
    }
    fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
        self.delegate.ignorable_whitespace(ch)
    }
    fn start_element(
        &mut self,
        _uri: &str,
        _local: &str,
        _q: &str,
        _atts: &Attributes,
    ) -> SaxResult {
        if self.add_space_between_elements {
            self.delegate.characters(" ")?;
        }
        Ok(())
    }
    fn start_document(&mut self) -> SaxResult {
        self.delegate.start_document()
    }
    fn end_document(&mut self) -> SaxResult {
        self.delegate.end_document()
    }
    fn as_string(&self) -> String {
        self.delegate.as_string()
    }
}
