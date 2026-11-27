// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.extractor` (as needed so far):
//! `EmbeddedDocumentExtractor`, `DocumentSelector`,
//! `ParsingEmbeddedDocumentExtractor` and `EmbeddedDocumentUtil`.

pub mod embedded_document_util;
mod embedded_metadata_lookup;
mod parsing_embedded_document_extractor;

use std::fmt;

use crate::error::TikaError;
use crate::io::TikaInputStream;
use crate::metadata::Metadata;
use crate::parser::ParseContext;
use crate::sax::ContentHandler;

pub use embedded_metadata_lookup::{EmbeddedMetadataLookup, ParentMetadata};
pub use parsing_embedded_document_extractor::ParsingEmbeddedDocumentExtractor;

/// `EmbeddedDocumentExtractor`: what a container parser does with each
/// document it finds. Lives in the `ParseContext` as
/// `Arc<dyn EmbeddedDocumentExtractor>`; see
/// [`embedded_document_util::get_embedded_document_extractor`].
pub trait EmbeddedDocumentExtractor: fmt::Debug + Send + Sync {
    /// `shouldParseEmbedded(metadata, context)`. `Err` for a limit that is
    /// configured to fail the parse (Java throws the unchecked
    /// `EmbeddedLimitReachedException`).
    fn should_parse_embedded(
        &self,
        metadata: &Metadata,
        context: &ParseContext,
    ) -> Result<bool, TikaError>;

    /// `parseEmbedded(stream, handler, metadata, context, outputHtml)`.
    /// Java declares `SAXException` and `IOException` (plus the unchecked
    /// limit exceptions); all come back as `TikaError`.
    fn parse_embedded(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
        output_html: bool,
    ) -> Result<(), TikaError>;
}

/// `DocumentSelector`: picks the embedded documents to parse, by their
/// metadata. Lives in the `ParseContext` as `Arc<dyn DocumentSelector>`.
pub trait DocumentSelector: Send + Sync {
    /// `select(metadata)`.
    fn select(&self, metadata: &Metadata) -> bool;
}
