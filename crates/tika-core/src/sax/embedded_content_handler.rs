// SPDX-License-Identifier: Apache-2.0

//! Ports of `org.apache.tika.sax.EmbeddedContentHandler` and
//! `XHTMLBalancingHandler`.

use crate::sax::{Attributes, ContentHandler, SaxResult};

/// Passes everything but `startDocument`/`endDocument`, so an embedded
/// document's events land inside the container's document.
pub struct EmbeddedContentHandler<'a> {
    handler: Box<dyn ContentHandler + 'a>,
}

impl<'a> EmbeddedContentHandler<'a> {
    pub fn new(handler: impl ContentHandler + 'a) -> Self {
        EmbeddedContentHandler {
            handler: Box::new(handler),
        }
    }
}

impl ContentHandler for EmbeddedContentHandler<'_> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut *self.handler)
    }

    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(&*self.handler)
    }

    fn start_document(&mut self) -> SaxResult {
        Ok(())
    }

    fn end_document(&mut self) -> SaxResult {
        Ok(())
    }
}

/// Remembers the open elements, so that after an aborted parse they can be
/// closed ([`drain_open_elements`](Self::drain_open_elements)) and the
/// enclosing markup stays well formed.
pub struct XhtmlBalancingHandler<'a> {
    handler: Box<dyn ContentHandler + 'a>,
    /// `(uri, localName, qName)`, innermost last.
    open_elements: Vec<(String, String, String)>,
}

impl<'a> XhtmlBalancingHandler<'a> {
    pub fn new(handler: impl ContentHandler + 'a) -> Self {
        XhtmlBalancingHandler {
            handler: Box::new(handler),
            open_elements: Vec::new(),
        }
    }

    /// `drainOpenElements()`: close every open element, innermost first.
    pub fn drain_open_elements(&mut self) -> SaxResult {
        while let Some((uri, local_name, q_name)) = self.open_elements.pop() {
            if let Err(e) = self.handler.end_element(&uri, &local_name, &q_name) {
                self.handle_exception(e)?;
            }
        }
        Ok(())
    }

    /// `openElementCount()`.
    pub fn open_element_count(&self) -> usize {
        self.open_elements.len()
    }
}

impl ContentHandler for XhtmlBalancingHandler<'_> {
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
        q_name: &str,
        atts: &Attributes,
    ) -> SaxResult {
        self.open_elements
            .push((uri.to_string(), local_name.to_string(), q_name.to_string()));
        match self.handler.start_element(uri, local_name, q_name, atts) {
            Ok(()) => Ok(()),
            Err(e) => self.handle_exception(e),
        }
    }

    /// Pops best-effort: an unbalanced end still goes downstream, for a
    /// validator to see.
    fn end_element(&mut self, uri: &str, local_name: &str, q_name: &str) -> SaxResult {
        self.open_elements.pop();
        match self.handler.end_element(uri, local_name, q_name) {
            Ok(()) => Ok(()),
            Err(e) => self.handle_exception(e),
        }
    }
}
