// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.digest`: `Digester`, `DigesterFactory`,
//! `SkipContainerDocumentDigest`, `DigestHelper`, `InputStreamDigester`,
//! `CompositeDigester`, `DigestDef`, `Encoder` and the digest sinks.

mod composite_digester;
mod digest_def;
mod digest_sink;
mod encoder;
mod input_stream_digester;

use std::fmt;
use std::io::{self, Write};
use std::sync::Arc;

pub use composite_digester::CompositeDigester;
pub use digest_def::{Algorithm, DigestDef, Encoding};
pub use digest_sink::{DigestSink, DigestSinkBody, MEMORY_THRESHOLD, Publish, SinkControl};
pub use encoder::Encoder;
pub use input_stream_digester::InputStreamDigester;

use crate::extractor::{DefaultEmbeddedStreamTranslator, EmbeddedStreamTranslator};
use crate::io::TikaInputStream;
use crate::io::cache_memory_budget::CacheMemoryBudget;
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

    /// `digestSink(m, context)`: a sink that digests what is written to
    /// it, and sets the values on the metadata given to its committed
    /// [`close`](DigestSink::close).
    ///
    /// The default buffers what is written (in memory up to
    /// [`MEMORY_THRESHOLD`], then in a temp file) and runs
    /// [`digest`](Self::digest) over it; a digester that can stream
    /// overrides it.
    fn digest_sink(&self, _context: &ParseContext) -> io::Result<DigestSink<'_>> {
        Ok(DigestSink::new(digest_sink::BufferingDigestSink::new(self)))
    }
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

/// Counts what passes through to the sink (commons-io
/// `CountingOutputStream`).
struct Counting<'s, 'a> {
    sink: &'s mut DigestSink<'a>,
    count: u64,
}

impl Write for Counting<'_, '_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.sink.write(buf)?;
        self.count += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.sink.flush()
    }
}

/// `DigestHelper.maybeDigest(tis, metadata, context)`: digest the
/// document when the context has a [`DigesterFactory`], unless it is the
/// container (depth 0) and the container is to be skipped.
///
/// When an embedded-stream translator wants the stream (an OLE2 wrapper,
/// say), the digest is of the translation, through the digester's sink,
/// and published only when the translator wrote something and did not
/// fail; the stream is rewound either way. Java's translator is a
/// `DefaultEmbeddedStreamTranslator` of the translators its
/// `ServiceLoader` finds; here it is the context's
/// [`DefaultEmbeddedStreamTranslator`], if any (tika-core has no
/// translators).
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
    let digester = factory.build();
    let translator = context.get::<DefaultEmbeddedStreamTranslator>();
    let Some(translator) = translator else {
        return digester.digest(tis, metadata, context);
    };
    if !translator.should_translate(tis, metadata)? {
        return digester.digest(tis, metadata, context);
    }
    // the translator consumes the stream: rewind it after
    tis.enable_rewind_with(context.get_arc::<CacheMemoryBudget>())?;
    let result = translate_into_sink(translator, &*digester, tis, metadata, context);
    let rewound = tis.rewind();
    result?;
    rewound
}

fn translate_into_sink(
    translator: &DefaultEmbeddedStreamTranslator,
    digester: &dyn Digester,
    tis: &mut TikaInputStream,
    metadata: &mut Metadata,
    context: &ParseContext,
) -> io::Result<()> {
    let mut sink = digester.digest_sink(context)?;
    // counted, because returning normally is not producing the content:
    // a translator that writes nothing must not publish the digest of
    // zero bytes. (Java also shields the sink from the translator's
    // close; a Rust `Write` cannot be closed.)
    let mut counted = Counting {
        sink: &mut sink,
        count: 0,
    };
    let translated = translator.translate(tis, metadata, &mut counted);
    let count = counted.count;
    match translated {
        Ok(()) => {
            if count > 0 {
                sink.commit();
            }
            sink.close(metadata, context)
        }
        Err(e) => {
            // a close failure must not hide why the translation failed
            if let Err(close) = sink.release() {
                log::debug!("suppressed close failure: {close}");
            }
            Err(e)
        }
    }
}
