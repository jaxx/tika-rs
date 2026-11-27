// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.xpath.MatchingContentHandler`.

use std::fmt;
use std::sync::Arc;

use crate::sax::xpath::{ELEMENT, Matcher};
use crate::sax::{Attributes, ContentHandler, SaxResult};

/// Passes on only the events the [`Matcher`] selects: matching elements
/// (with their matching attributes), and text where text matches. An
/// element with matching attributes but not itself matched is passed on
/// too, and from then on treated as matched. Processing instructions are
/// dropped.
pub struct MatchingContentHandler<'a> {
    handler: Box<dyn ContentHandler + 'a>,
    matchers: Vec<Arc<Matcher>>,
    matcher: Arc<Matcher>,
}

impl fmt::Debug for MatchingContentHandler<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MatchingContentHandler")
            .field("matcher", &self.matcher)
            .field("depth", &self.matchers.len())
            .finish_non_exhaustive()
    }
}

impl<'a> MatchingContentHandler<'a> {
    pub fn new(delegate: impl ContentHandler + 'a, matcher: Arc<Matcher>) -> Self {
        MatchingContentHandler {
            handler: Box::new(delegate),
            matchers: Vec::new(),
            matcher,
        }
    }
}

impl ContentHandler for MatchingContentHandler<'_> {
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
        let parent = Arc::clone(&self.matcher);
        self.matcher = parent.descend(uri, local_name);
        self.matchers.push(parent);
        let mut matches = Attributes::new();
        for i in 0..atts.get_length() {
            let attribute_uri = atts.get_uri(i).unwrap_or_default();
            let attribute_name = atts.get_local_name(i).unwrap_or_default();
            if self
                .matcher
                .matches_attribute(attribute_uri, attribute_name)
            {
                matches.add_attribute(
                    attribute_uri,
                    attribute_name,
                    atts.get_q_name(i).unwrap_or_default(),
                    atts.get_type(i).unwrap_or_default(),
                    atts.get_value(i).unwrap_or_default(),
                );
            }
        }
        if self.matcher.matches_element() || matches.get_length() > 0 {
            let r = self.handler.start_element(uri, local_name, name, &matches);
            if let Err(e) = r {
                self.handle_exception(e)?;
            }
            if !self.matcher.matches_element() {
                self.matcher = Arc::new(Matcher::Composite(
                    Arc::clone(&self.matcher),
                    Arc::clone(&ELEMENT),
                ));
            }
        }
        Ok(())
    }

    fn end_element(&mut self, uri: &str, local_name: &str, name: &str) -> SaxResult {
        let mut r = Ok(());
        if self.matcher.matches_element()
            && let Err(e) = self.handler.end_element(uri, local_name, name)
        {
            r = self.handle_exception(e);
        }
        if let Some(m) = self.matchers.pop() {
            self.matcher = m;
        }
        r
    }

    fn characters(&mut self, ch: &str) -> SaxResult {
        if !self.matcher.matches_text() {
            return Ok(());
        }
        match self.handler.characters(ch) {
            Ok(()) => Ok(()),
            Err(e) => self.handle_exception(e),
        }
    }

    fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
        if !self.matcher.matches_text() {
            return Ok(());
        }
        match self.handler.ignorable_whitespace(ch) {
            Ok(()) => Ok(()),
            Err(e) => self.handle_exception(e),
        }
    }

    fn processing_instruction(&mut self, _target: &str, _data: &str) -> SaxResult {
        Ok(())
    }

    fn skipped_entity(&mut self, name: &str) -> SaxResult {
        if !self.matcher.matches_text() {
            return Ok(());
        }
        match self.handler.skipped_entity(name) {
            Ok(()) => Ok(()),
            Err(e) => self.handle_exception(e),
        }
    }
}
