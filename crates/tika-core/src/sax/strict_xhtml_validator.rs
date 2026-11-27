// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.StrictXHTMLValidator`.

use std::collections::HashSet;

use crate::error::TikaError;
use crate::sax::{Attributes, ContentHandler, SaxResult};

/// Fails on a malformed event stream instead of passing it on: a second
/// `startDocument`/`endDocument`, an end element that does not close the
/// innermost open one, elements still open at the end, events after the
/// end, and duplicate attributes. For tests and debugging parsers.
pub struct StrictXhtmlValidator<'a> {
    handler: Box<dyn ContentHandler + 'a>,
    /// `(uri, localName, qName)`, innermost last
    open_elements: Vec<(String, String, String)>,
    document_started: bool,
    document_ended: bool,
}

fn fail(message: impl std::fmt::Display) -> TikaError {
    TikaError::sax(format!("StrictXHTMLValidator: {message}"))
}

/// `display(qName, localName)`.
fn display<'s>(q_name: &'s str, local_name: &'s str) -> &'s str {
    if q_name.is_empty() {
        local_name
    } else {
        q_name
    }
}

/// `QName.qOrLocal()`.
fn q_or_local(open: &(String, String, String)) -> &str {
    if open.2.is_empty() { &open.1 } else { &open.2 }
}

impl<'a> StrictXhtmlValidator<'a> {
    pub fn new(handler: impl ContentHandler + 'a) -> Self {
        StrictXhtmlValidator {
            handler: Box::new(handler),
            open_elements: Vec::new(),
            document_started: false,
            document_ended: false,
        }
    }

    fn ensure_not_ended(&self, event: &str) -> SaxResult {
        if self.document_ended {
            return Err(fail(format!("{event} arrived after endDocument")));
        }
        Ok(())
    }

    /// `(uri, localName)` pairs unique, as XML namespaces require, and raw
    /// qnames too: the serializers write qnames.
    fn check_attributes_unique(q_name: &str, local_name: &str, atts: &Attributes) -> SaxResult {
        let n = atts.get_length();
        if n < 2 {
            return Ok(());
        }
        let mut seen_uri_local = HashSet::new();
        let mut seen_q_names = HashSet::new();
        for i in 0..n {
            let uri = atts.get_uri(i).unwrap_or("");
            let local = atts.get_local_name(i).unwrap_or("");
            let qn = atts.get_q_name(i).unwrap_or("");
            if !seen_uri_local.insert((uri, local)) {
                let name = if uri.is_empty() {
                    local.to_string()
                } else {
                    format!("{{{uri}}}{local}")
                };
                return Err(fail(format!(
                    "duplicate attribute on <{}>: {name}",
                    display(q_name, local_name)
                )));
            }
            if !qn.is_empty() && !seen_q_names.insert(qn) {
                return Err(fail(format!(
                    "duplicate attribute qname on <{}>: {qn}",
                    display(q_name, local_name)
                )));
            }
        }
        Ok(())
    }

    /// `ContentHandlerDecorator`'s forwarding: errors through
    /// `handle_exception`.
    fn forward(&mut self, f: impl FnOnce(&mut dyn ContentHandler) -> SaxResult) -> SaxResult {
        match f(&mut *self.handler) {
            Ok(()) => Ok(()),
            Err(e) => self.handle_exception(e),
        }
    }
}

impl ContentHandler for StrictXhtmlValidator<'_> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut *self.handler)
    }

    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(&*self.handler)
    }

    fn start_document(&mut self) -> SaxResult {
        if self.document_started {
            return Err(fail("startDocument called twice"));
        }
        if self.document_ended {
            return Err(fail("startDocument after endDocument"));
        }
        self.document_started = true;
        self.forward(|h| h.start_document())
    }

    fn end_document(&mut self) -> SaxResult {
        if self.document_ended {
            return Err(fail("endDocument called twice"));
        }
        if let Some(top) = self.open_elements.last() {
            return Err(fail(format!(
                "endDocument with {} unclosed element(s); topmost was <{}>",
                self.open_elements.len(),
                q_or_local(top)
            )));
        }
        self.document_ended = true;
        self.forward(|h| h.end_document())
    }

    fn start_element(
        &mut self,
        uri: &str,
        local_name: &str,
        q_name: &str,
        atts: &Attributes,
    ) -> SaxResult {
        self.ensure_not_ended(&format!("startElement <{}>", display(q_name, local_name)))?;
        Self::check_attributes_unique(q_name, local_name, atts)?;
        self.open_elements
            .push((uri.to_string(), local_name.to_string(), q_name.to_string()));
        self.forward(|h| h.start_element(uri, local_name, q_name, atts))
    }

    fn end_element(&mut self, uri: &str, local_name: &str, q_name: &str) -> SaxResult {
        let shown = display(q_name, local_name);
        self.ensure_not_ended(&format!("endElement </{shown}>"))?;
        let Some(top) = self.open_elements.pop() else {
            return Err(fail(format!(
                "endElement </{shown}> with no matching startElement"
            )));
        };
        // parsers vary in which names they fill: (uri, localName) or qName
        let uri_local_match = top.0 == uri && top.1 == local_name && !top.1.is_empty();
        let q_name_match = !top.2.is_empty() && top.2 == q_name;
        if !uri_local_match && !q_name_match {
            return Err(fail(format!(
                "endElement </{shown}> does not match topmost open element <{}>",
                q_or_local(&top)
            )));
        }
        self.forward(|h| h.end_element(uri, local_name, q_name))
    }

    fn characters(&mut self, ch: &str) -> SaxResult {
        self.ensure_not_ended("characters")?;
        self.forward(|h| h.characters(ch))
    }

    fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
        self.ensure_not_ended("ignorableWhitespace")?;
        self.forward(|h| h.ignorable_whitespace(ch))
    }

    fn processing_instruction(&mut self, target: &str, data: &str) -> SaxResult {
        self.ensure_not_ended("processingInstruction")?;
        self.forward(|h| h.processing_instruction(target, data))
    }

    fn start_prefix_mapping(&mut self, prefix: &str, uri: &str) -> SaxResult {
        self.ensure_not_ended("startPrefixMapping")?;
        self.forward(|h| h.start_prefix_mapping(prefix, uri))
    }

    fn end_prefix_mapping(&mut self, prefix: &str) -> SaxResult {
        self.ensure_not_ended("endPrefixMapping")?;
        self.forward(|h| h.end_prefix_mapping(prefix))
    }

    fn skipped_entity(&mut self, name: &str) -> SaxResult {
        self.ensure_not_ended("skippedEntity")?;
        self.forward(|h| h.skipped_entity(name))
    }
}
