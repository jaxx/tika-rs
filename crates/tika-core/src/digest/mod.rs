// SPDX-License-Identifier: Apache-2.0

//! Port of the `org.apache.tika.digest` entry points: `Digester`,
//! `DigesterFactory`, `SkipContainerDocumentDigest` and `DigestHelper`.
//! The digesters themselves (`InputStreamDigester`, `CompositeDigester`,
//! the sinks) come with the module that provides them.

use std::fmt;
use std::io;
use std::sync::Arc;

use crate::io::TikaInputStream;
use crate::metadata::{Metadata, tika_core_properties};
use crate::parser::ParseContext;

/// `Digester`: computes digests of a stream into metadata, leaving the
/// stream readable from the start.
pub trait Digester {
    /// `digest(tis, metadata, context)`.
    fn digest(
        &self,
        tis: &mut TikaInputStream,
        metadata: &mut Metadata,
        context: &ParseContext,
    ) -> io::Result<()>;
}

/// `DigesterFactory`: builds a [`Digester`] per document. Lives in the
/// `ParseContext` as `Arc<dyn DigesterFactory>`.
pub trait DigesterFactory: fmt::Debug + Send + Sync {
    /// `build()`.
    fn build(&self) -> Box<dyn Digester>;

    /// `isSkipContainerDocumentDigest()`: digest only embedded documents.
    fn is_skip_container_document_digest(&self) -> bool {
        false
    }
}

/// `SkipContainerDocumentDigest`: a context marker that skips the
/// container's own digest.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SkipContainerDocumentDigest;

impl SkipContainerDocumentDigest {
    /// `INSTANCE`.
    pub const INSTANCE: SkipContainerDocumentDigest = SkipContainerDocumentDigest;

    /// `shouldSkip(context)`.
    pub fn should_skip(context: &ParseContext) -> bool {
        context.get::<SkipContainerDocumentDigest>().is_some()
    }
}

/// `DigestHelper.maybeDigest(tis, metadata, context)`: digest the
/// document when the context has a [`DigesterFactory`], unless it is the
/// container (depth 0) and the container is to be skipped.
///
/// Java first offers the stream to a `DefaultEmbeddedStreamTranslator` of
/// the translators its `ServiceLoader` finds (none in tika-core) and
/// digests the translation; that path waits for `Digester.digestSink`, so
/// the stream is digested as is.
pub fn maybe_digest(
    tis: &mut TikaInputStream,
    metadata: &mut Metadata,
    context: &ParseContext,
) -> io::Result<()> {
    let Some(factory) = context.get::<Arc<dyn DigesterFactory>>() else {
        return Ok(());
    };
    let skip_container = factory.is_skip_container_document_digest()
        || SkipContainerDocumentDigest::should_skip(context);
    if skip_container {
        let depth = metadata.get_int(&tika_core_properties::EMBEDDED_DEPTH);
        if depth.is_none_or(|d| d == 0) {
            return Ok(());
        }
    }
    factory.build().digest(tis, metadata, context)
}
