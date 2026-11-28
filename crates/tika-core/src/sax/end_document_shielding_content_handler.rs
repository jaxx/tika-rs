// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.EndDocumentShieldingContentHandler`.

use std::fmt;

use crate::sax::{ContentHandler, SaxResult};

/// Holds back `endDocument`: it is only noted, and reaches the decorated
/// handler when [`really_end_document`](Self::really_end_document) is
/// called. For a parser that feeds several XML parts into one handler.
pub struct EndDocumentShieldingContentHandler<'a> {
    handler: Box<dyn ContentHandler + 'a>,
    end_document_called: bool,
}

impl fmt::Debug for EndDocumentShieldingContentHandler<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EndDocumentShieldingContentHandler")
            .field("end_document_called", &self.end_document_called)
            .finish_non_exhaustive()
    }
}

impl<'a> EndDocumentShieldingContentHandler<'a> {
    pub fn new(handler: impl ContentHandler + 'a) -> Self {
        EndDocumentShieldingContentHandler {
            handler: Box::new(handler),
            end_document_called: false,
        }
    }

    /// `reallyEndDocument()`: the decorator's own `endDocument`.
    pub fn really_end_document(&mut self) -> SaxResult {
        match self.handler.end_document() {
            Ok(()) => Ok(()),
            Err(e) => self.handle_exception(e),
        }
    }

    /// `isEndDocumentWasCalled()`.
    pub fn is_end_document_was_called(&self) -> bool {
        self.end_document_called
    }
}

impl ContentHandler for EndDocumentShieldingContentHandler<'_> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut *self.handler)
    }

    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(&*self.handler)
    }

    fn end_document(&mut self) -> SaxResult {
        self.end_document_called = true;
        Ok(())
    }
}
