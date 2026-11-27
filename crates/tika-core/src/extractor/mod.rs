// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.extractor` (as needed so far):
//! `EmbeddedDocumentExtractor`, `DocumentSelector`,
//! `ParsingEmbeddedDocumentExtractor`, `EmbeddedDocumentUtil`, the container
//! extractors, the stream translators and the unpack hooks.

mod container_extractor;
pub mod embedded_document_util;
mod embedded_metadata_lookup;
mod embedded_stream_translator;
mod parsing_embedded_document_extractor;
mod unpack;

use std::fmt;

use crate::error::TikaError;
use crate::io::TikaInputStream;
use crate::metadata::Metadata;
use crate::parser::ParseContext;
use crate::sax::ContentHandler;

pub use container_extractor::{
    ContainerExtractor, EmbeddedResourceHandler, ParserContainerExtractor,
};
pub use embedded_metadata_lookup::{EmbeddedMetadataLookup, ParentMetadata};
pub use embedded_stream_translator::{DefaultEmbeddedStreamTranslator, EmbeddedStreamTranslator};
pub use parsing_embedded_document_extractor::ParsingEmbeddedDocumentExtractor;
pub use unpack::{ACCEPT_ALL, AcceptAll, UnpackHandler, UnpackSelector};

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

/// `SkipEmbeddedDocumentSelector`: selects no embedded document, so none
/// is parsed.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SkipEmbeddedDocumentSelector;

impl DocumentSelector for SkipEmbeddedDocumentSelector {
    fn select(&self, _metadata: &Metadata) -> bool {
        false
    }
}
