// SPDX-License-Identifier: Apache-2.0

//! Ports of `org.apache.tika.extractor.EmbeddedMetadataLookup` and
//! `ParentMetadata`.

use std::sync::Arc;

use crate::metadata::Metadata;
use crate::sax::AbstractRecursiveParserWrapperHandler;

/// `EmbeddedMetadataLookup`: in the context during a
/// [`RecursiveParserWrapper`](crate::parser::RecursiveParserWrapper)
/// parse, the metadata kept so far for each embedded document.
#[derive(Debug, Clone)]
pub struct EmbeddedMetadataLookup {
    handler: Arc<dyn AbstractRecursiveParserWrapperHandler>,
}

impl EmbeddedMetadataLookup {
    pub fn new(handler: Arc<dyn AbstractRecursiveParserWrapperHandler>) -> Self {
        EmbeddedMetadataLookup { handler }
    }

    /// `kept(idPath)`: a copy of the metadata kept for the document with
    /// that `X-TIKA:embedded_id_path`, if it has finished.
    pub fn kept(&self, id_path: Option<&str>) -> Option<Metadata> {
        id_path.and_then(|p| self.handler.get_embedded_metadata(p))
    }
}

/// `ParentMetadata`: in the context while an embedded document is parsed,
/// the metadata of the document that contains it.
///
/// Java holds the parent's live object; this is a copy taken when the
/// parent's own parse began, so it lacks what the parent's parser has set
/// since.
#[derive(Debug, Clone)]
pub struct ParentMetadata {
    metadata: Metadata,
}

impl ParentMetadata {
    pub fn new(metadata: Metadata) -> Self {
        ParentMetadata { metadata }
    }

    /// `getMetadata()`.
    pub fn get_metadata(&self) -> &Metadata {
        &self.metadata
    }
}
