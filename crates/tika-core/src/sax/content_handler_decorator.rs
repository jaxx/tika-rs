// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.ContentHandlerDecorator`.

use std::fmt;

use crate::sax::{ContentHandler, DefaultHandler};

/// Forwards every event to the decorated handler. Java code subclasses it
/// (often anonymously) to change a few events; in Rust, a type implements
/// [`ContentHandler::delegate`] and overrides those events instead. This
/// struct is the plain decorator, and a ready base to wrap.
pub struct ContentHandlerDecorator<'a> {
    handler: Box<dyn ContentHandler + 'a>,
}

impl fmt::Debug for ContentHandlerDecorator<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ContentHandlerDecorator")
            .finish_non_exhaustive()
    }
}

impl Default for ContentHandlerDecorator<'_> {
    /// The protected no-argument constructor: decorates a `DefaultHandler`.
    fn default() -> Self {
        ContentHandlerDecorator::new(DefaultHandler)
    }
}

impl<'a> ContentHandlerDecorator<'a> {
    pub fn new(handler: impl ContentHandler + 'a) -> Self {
        ContentHandlerDecorator {
            handler: Box::new(handler),
        }
    }

    /// `setContentHandler(handler)`: decorate another handler.
    pub fn set_content_handler(&mut self, handler: impl ContentHandler + 'a) {
        self.handler = Box::new(handler);
    }
}

impl ContentHandler for ContentHandlerDecorator<'_> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut *self.handler)
    }

    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(&*self.handler)
    }
}
