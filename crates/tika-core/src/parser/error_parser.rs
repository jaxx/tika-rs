// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.ErrorParser`.

use std::collections::BTreeSet;

use crate::error::TikaError;
use crate::io::TikaInputStream;
use crate::metadata::Metadata;
use crate::mime::MediaType;
use crate::parser::{ParseContext, Parser};
use crate::sax::ContentHandler;

/// `ErrorParser`: supports no types and fails every parse with
/// `TikaException("Parse error")`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ErrorParser;

impl ErrorParser {
    /// `ErrorParser.INSTANCE`.
    pub const INSTANCE: ErrorParser = ErrorParser;
}

impl Parser for ErrorParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::new()
    }

    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        _handler: &mut dyn ContentHandler,
        _metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        Err(TikaError::tika("Parse error"))
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.ErrorParser"
    }
}
