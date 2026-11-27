// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.DelegatingParser`.

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::error::TikaError;
use crate::io::TikaInputStream;
use crate::metadata::Metadata;
use crate::mime::MediaType;
use crate::parser::{EmptyParser, ParseContext, Parser};
use crate::sax::ContentHandler;

/// Parses with the context's parser (`Arc<dyn Parser>`), else an
/// [`EmptyParser`]: how an embedded document reaches the parser the
/// top-level parse installed.
#[derive(Debug, Default, Clone, Copy)]
pub struct DelegatingParser;

impl DelegatingParser {
    /// `getDelegateParser(context)`.
    pub fn get_delegate_parser(context: &ParseContext) -> Arc<dyn Parser> {
        context
            .get::<Arc<dyn Parser>>()
            .cloned()
            .unwrap_or_else(|| Arc::new(EmptyParser))
    }
}

impl Parser for DelegatingParser {
    fn get_supported_types(&self, context: &ParseContext) -> BTreeSet<MediaType> {
        Self::get_delegate_parser(context).get_supported_types(context)
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        Self::get_delegate_parser(context).parse(tis, handler, metadata, context)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.DelegatingParser"
    }
}
