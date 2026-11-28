// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.extractor.EmbeddedStreamTranslator` and
//! `DefaultEmbeddedStreamTranslator`.

use std::io;
use std::sync::Arc;

use crate::io::TikaInputStream;
use crate::metadata::Metadata;
use crate::utils::compare_utils::compare_class_name;

/// `EmbeddedStreamTranslator`: turns an embedded stream that is not the
/// document itself (an OLE2 wrapper, say) into the document's bytes.
pub trait EmbeddedStreamTranslator: Send + Sync {
    /// `shouldTranslate(inputStream, metadata)`: sniffs the stream, and
    /// resets it when it read any bytes.
    fn should_translate(
        &self,
        tis: &mut TikaInputStream,
        metadata: &mut Metadata,
    ) -> io::Result<bool>;

    /// `translate(inputStream, metadata, os)`: consumes the stream and
    /// writes the translation to `os`.
    fn translate(
        &self,
        tis: &mut TikaInputStream,
        metadata: &mut Metadata,
        os: &mut dyn io::Write,
    ) -> io::Result<()>;

    /// Java `getClass().getName()`: orders the loaded translators.
    fn class_name(&self) -> &'static str {
        std::any::type_name::<Self>()
    }
}

/// `DefaultEmbeddedStreamTranslator`: the first loaded translator that
/// wants the stream.
///
/// Java discovers the translators with its `ServiceLoader`; here the caller
/// passes them ([`with_translators`](Self::with_translators)). tika-core
/// itself provides none.
#[derive(Clone, Default)]
pub struct DefaultEmbeddedStreamTranslator {
    translators: Vec<Arc<dyn EmbeddedStreamTranslator>>,
}

impl DefaultEmbeddedStreamTranslator {
    /// `new DefaultEmbeddedStreamTranslator()`, with nothing loaded.
    pub fn new() -> Self {
        Self::default()
    }

    /// The translators Java's `ServiceLoader` would find, ordered as
    /// `ServiceLoaderUtils.sortLoadedClasses` does (by class name, Tika's
    /// own last).
    pub fn with_translators(mut translators: Vec<Arc<dyn EmbeddedStreamTranslator>>) -> Self {
        translators.sort_by(|a, b| compare_class_name(a.class_name(), b.class_name()));
        DefaultEmbeddedStreamTranslator { translators }
    }

    /// The translators, in the order they are asked.
    pub fn translators(&self) -> &[Arc<dyn EmbeddedStreamTranslator>] {
        &self.translators
    }
}

impl EmbeddedStreamTranslator for DefaultEmbeddedStreamTranslator {
    fn should_translate(
        &self,
        tis: &mut TikaInputStream,
        metadata: &mut Metadata,
    ) -> io::Result<bool> {
        for translator in &self.translators {
            if translator.should_translate(tis, metadata)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The first translator that wants the stream translates it; nothing
    /// is written when none does.
    fn translate(
        &self,
        tis: &mut TikaInputStream,
        metadata: &mut Metadata,
        os: &mut dyn io::Write,
    ) -> io::Result<()> {
        for translator in &self.translators {
            if translator.should_translate(tis, metadata)? {
                return translator.translate(tis, metadata, os);
            }
        }
        Ok(())
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.extractor.DefaultEmbeddedStreamTranslator"
    }
}
