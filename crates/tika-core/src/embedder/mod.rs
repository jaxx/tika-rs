// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.embedder`: writing metadata into a document.

mod external_embedder;

use std::collections::BTreeSet;
use std::io::Write;

pub use external_embedder::{ExternalEmbedder, MetadataCommandArguments};

use crate::error::TikaError;
use crate::io::TikaInputStream;
use crate::metadata::Metadata;
use crate::mime::MediaType;
use crate::parser::ParseContext;

/// `Embedder`: embeds the given metadata into a document, writing the
/// result to an output stream.
///
/// Implementations should update only the fields present in the
/// metadata, set a field to empty for an empty value, and set it in every
/// metadata container of the format where that is appropriate.
pub trait Embedder: Send + Sync {
    /// `getSupportedEmbedTypes(context)`.
    fn get_supported_embed_types(&self, context: &ParseContext) -> BTreeSet<MediaType>;

    /// `embed(metadata, originalStream, outputStream, context)`: reads
    /// the document from `tis` (consumed, not closed) and writes it, with
    /// the metadata embedded, to `out`.
    fn embed(
        &self,
        metadata: &mut Metadata,
        tis: &mut TikaInputStream,
        out: &mut dyn Write,
        context: &mut ParseContext,
    ) -> Result<(), TikaError>;
}
