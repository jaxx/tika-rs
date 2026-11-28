// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.ExpandedTitleContentHandler`.

use std::fmt;

use crate::sax::{ContentHandler, DefaultHandler};

/// A plain decorator. Java's version makes the JDK's `TransformerHandler`
/// write an empty XHTML `title` as `<title></title>`, not `<title/>`: an
/// empty `characters` inside the title becomes a 1-character call on an
/// empty array, which closes the start tag before it throws (and the
/// exception is swallowed). The port's serializers
/// ([`ToXmlContentHandler`](crate::sax::ToXmlContentHandler) and co.)
/// already close a pending start tag on an empty `characters` call, so
/// every event passes through unchanged.
pub struct ExpandedTitleContentHandler<'a> {
    handler: Box<dyn ContentHandler + 'a>,
}

impl fmt::Debug for ExpandedTitleContentHandler<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExpandedTitleContentHandler")
            .finish_non_exhaustive()
    }
}

impl Default for ExpandedTitleContentHandler<'_> {
    /// `new ExpandedTitleContentHandler()`: decorates a `DefaultHandler`.
    fn default() -> Self {
        Self::new(DefaultHandler)
    }
}

impl<'a> ExpandedTitleContentHandler<'a> {
    pub fn new(handler: impl ContentHandler + 'a) -> Self {
        ExpandedTitleContentHandler {
            handler: Box::new(handler),
        }
    }
}

impl ContentHandler for ExpandedTitleContentHandler<'_> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut *self.handler)
    }

    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(&*self.handler)
    }
}
