// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.TextAndAttributeContentHandler`.

use crate::java::java_trim;
use crate::sax::{Attributes, ContentHandler, SaxResult, TextContentHandler};

/// A [`TextContentHandler`] that also passes on, as text, the name and
/// attributes of every element that has any: `"name "`, then
/// `"attribute "` and `"value "` for each (each trimmed first).
#[derive(Debug)]
pub struct TextAndAttributeContentHandler<'a> {
    inner: TextContentHandler<'a>,
}

impl<'a> TextAndAttributeContentHandler<'a> {
    pub fn new(delegate: impl ContentHandler + 'a) -> Self {
        Self::with_spaces(delegate, false)
    }

    pub fn with_spaces(
        delegate: impl ContentHandler + 'a,
        add_space_between_elements: bool,
    ) -> Self {
        TextAndAttributeContentHandler {
            inner: TextContentHandler::with_spaces(delegate, add_space_between_elements),
        }
    }
}

/// Java subclasses `TextContentHandler`: every event but `startElement`
/// is its.
impl ContentHandler for TextAndAttributeContentHandler<'_> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut self.inner)
    }

    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(&self.inner)
    }

    fn start_element(
        &mut self,
        uri: &str,
        local_name: &str,
        q_name: &str,
        atts: &Attributes,
    ) -> SaxResult {
        self.inner.start_element(uri, local_name, q_name, atts)?;
        if atts.get_length() > 0 {
            self.inner
                .characters(&format!("{} ", java_trim(local_name)))?;
            for i in 0..atts.get_length() {
                let name = java_trim(atts.get_local_name(i).unwrap_or_default());
                let value = java_trim(atts.get_value(i).unwrap_or_default());
                self.inner.characters(&format!("{name} "))?;
                self.inner.characters(&format!("{value} "))?;
            }
        }
        Ok(())
    }
}
