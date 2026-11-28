// SPDX-License-Identifier: Apache-2.0

//! Ports of `org.apache.tika.parser.ParserPostProcessor` and
//! `RenderingParser`.

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::error::TikaError;
use crate::io::TikaInputStream;
use crate::metadata::Metadata;
use crate::mime::MediaType;
use crate::parser::{ParseContext, Parser};
use crate::renderer::Renderer;
use crate::sax::{BodyContentHandler, ContentHandler, TeeContentHandler, utf16_prefix};
use crate::utils::regex_utils;

/// `RenderingParser`: a parser that renders (pages, images); the
/// configured renderer is injected at load time.
pub trait RenderingParser {
    /// `setRenderer(renderer)`.
    fn set_renderer(&mut self, renderer: Option<Arc<dyn Renderer>>);
}

/// `ParserPostProcessor`: a decorator that also records the body text as
/// `fulltext`, its first 500 characters as `summary`, and the links in it
/// as `outlinks`.
pub struct ParserPostProcessor {
    parser: Arc<dyn Parser>,
}

impl ParserPostProcessor {
    pub fn new(parser: Arc<dyn Parser>) -> Self {
        ParserPostProcessor { parser }
    }
}

impl Parser for ParserPostProcessor {
    fn get_supported_types(&self, context: &ParseContext) -> BTreeSet<MediaType> {
        self.parser.get_supported_types(context)
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        // Java's BodyContentHandler(): into a string, 100 000 characters
        let mut tee = TeeContentHandler::new(vec![
            Box::new(handler),
            Box::new(BodyContentHandler::default()),
        ]);
        self.parser.parse(tis, &mut tee, metadata, context)?;
        let content = tee.handlers()[1].as_string();
        metadata.set_str("fulltext", content.as_str());
        // Java's substring(0, 500) counts UTF-16 units; a surrogate pair
        // it would split is left out
        metadata.set_str("summary", utf16_prefix(&content, 500));
        for link in regex_utils::extract_links(Some(&content)) {
            metadata.add_str("outlinks", link.as_str());
        }
        Ok(())
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.ParserPostProcessor"
    }

    fn wrapped_parser(&self) -> Option<Arc<dyn Parser>> {
        Some(Arc::clone(&self.parser))
    }
}
