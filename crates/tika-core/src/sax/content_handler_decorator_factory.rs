// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.ContentHandlerDecoratorFactory`.

use std::fmt;

use crate::metadata::Metadata;
use crate::parser::ParseContext;
use crate::sax::ContentHandler;

/// Wraps the caller's handler before a top-level parse
/// (`AutoDetectParserConfig`).
pub trait ContentHandlerDecoratorFactory: fmt::Debug + Send + Sync {
    /// `decorate(handler, metadata, context)`.
    fn decorate<'a>(
        &self,
        handler: Box<dyn ContentHandler + 'a>,
        metadata: &Metadata,
        context: &ParseContext,
    ) -> Box<dyn ContentHandler + 'a>;
}

/// `AutoDetectParserConfig`'s default: the handler unchanged.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopContentHandlerDecoratorFactory;

impl ContentHandlerDecoratorFactory for NoopContentHandlerDecoratorFactory {
    fn decorate<'a>(
        &self,
        handler: Box<dyn ContentHandler + 'a>,
        _metadata: &Metadata,
        _context: &ParseContext,
    ) -> Box<dyn ContentHandler + 'a> {
        handler
    }
}
