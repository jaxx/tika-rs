// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.RichTextContentHandler`.

use crate::java::io::Writer;
use crate::sax::{Attributes, ContentHandler, SaxResult, WriteOutContentHandler};

/// A [`WriteOutContentHandler`] that also writes an `img`'s `alt` as
/// `[image: alt]` and an `a`'s `name` as `[bookmark: name]`.
#[derive(Debug)]
pub struct RichTextContentHandler<'a> {
    inner: WriteOutContentHandler<'a>,
}

impl<'a> RichTextContentHandler<'a> {
    /// `new RichTextContentHandler(writer)`: no write limit.
    pub fn new(writer: impl Writer + 'a) -> Self {
        RichTextContentHandler {
            inner: WriteOutContentHandler::with_writer(writer, -1),
        }
    }
}

/// Java subclasses `WriteOutContentHandler`: every event but
/// `startElement` is its.
impl ContentHandler for RichTextContentHandler<'_> {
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
        // getValue(qName), whatever the namespace
        if local_name == "img"
            && let Some(alt) = atts.get_value_by_q_name("alt")
        {
            self.inner.characters(&format!("[image: {alt}]"))?;
        }
        if local_name == "a"
            && let Some(name) = atts.get_value_by_q_name("name")
        {
            self.inner.characters(&format!("[bookmark: {name}]"))?;
        }
        Ok(())
    }
}
