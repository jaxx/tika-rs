// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.BodyContentHandler`.

use std::fmt;
use std::sync::{Arc, LazyLock};

use crate::java::io::Writer;
use crate::sax::xpath::{Matcher, MatchingContentHandler, XPathParser};
use crate::sax::{ContentHandler, WriteOutContentHandler, XHTML};

/// `/xhtml:html/xhtml:body/descendant::node()`.
static MATCHER: LazyLock<Arc<Matcher>> = LazyLock::new(|| {
    XPathParser::with_prefix("xhtml", XHTML).parse("/xhtml:html/xhtml:body/descendant::node()")
});

/// Passes on only what is inside the XHTML `<body>`. The no-handler
/// constructors write the body text into a string (read it with
/// [`as_string`](ContentHandler::as_string)) under a write limit.
pub struct BodyContentHandler<'a> {
    handler: MatchingContentHandler<'a>,
}

impl fmt::Debug for BodyContentHandler<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BodyContentHandler").finish_non_exhaustive()
    }
}

impl Default for BodyContentHandler<'_> {
    /// `new BodyContentHandler()`: into a string, 100 000 characters.
    fn default() -> Self {
        Self::new(WriteOutContentHandler::default())
    }
}

impl<'a> BodyContentHandler<'a> {
    pub fn new(handler: impl ContentHandler + 'a) -> Self {
        BodyContentHandler {
            handler: MatchingContentHandler::new(handler, Arc::clone(&MATCHER)),
        }
    }

    /// `new BodyContentHandler(Writer)`: no write limit.
    pub fn with_writer(writer: impl Writer + 'a) -> Self {
        Self::new(WriteOutContentHandler::with_writer(writer, -1))
    }

    /// `new BodyContentHandler(writeLimit)`: into a string; `-1` is no
    /// limit.
    pub fn with_limit(write_limit: i32) -> Self {
        Self::new(WriteOutContentHandler::with_limit(write_limit))
    }
}

impl ContentHandler for BodyContentHandler<'_> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut self.handler)
    }

    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(&self.handler)
    }
}
