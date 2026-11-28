// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.digest.InputStreamDigester`.

use std::collections::HashMap;
use std::io::{self, Read};
use std::sync::{Arc, LazyLock, Mutex};

use crate::digest::digest_sink::{DigestSink, DigestSinkBody, Publish, SinkControl};
use crate::digest::{Digester, Encoder};
use crate::io::TikaInputStream;
use crate::io::cache_memory_budget::CacheMemoryBudget;
use crate::java::security::MessageDigest;
use crate::metadata::tika_core_properties::{self, NAMESPACE_PREFIX_DELIMITER, TIKA_META_PREFIX};
use crate::metadata::{Metadata, Property, http_headers};
use crate::parser::ParseContext;
use crate::utils::string_utils;

/// `METADATA_KEY_PROPERTIES`: one property per key.
static METADATA_KEY_PROPERTIES: LazyLock<Mutex<HashMap<String, Property>>> =
    LazyLock::new(Default::default);

/// `mintProperty(metadataKey)`: a `tk:digest:*` key is minted as the
/// registered digest property; any other as a plain internal one.
fn mint_property(metadata_key: &str) -> Property {
    let prefix = format!("{TIKA_META_PREFIX}digest{NAMESPACE_PREFIX_DELIMITER}");
    match metadata_key.strip_prefix(&prefix) {
        Some(suffix) => tika_core_properties::digest_property(suffix),
        None => Property::internal_text(metadata_key),
    }
}

/// `setContentLength`: only when not set already.
fn set_content_length(length: u64, metadata: &mut Metadata) {
    if string_utils::is_blank(metadata.get(&http_headers::CONTENT_LENGTH)) {
        metadata.set(&http_headers::CONTENT_LENGTH, length.to_string().as_str());
    }
}

/// `InputStreamDigester`: reads the whole stream through a
/// [`MessageDigest`], then rewinds it for the parse.
#[derive(Clone)]
pub struct InputStreamDigester {
    algorithm: String,
    metadata_property: Property,
    encoder: Arc<dyn Encoder>,
}

impl std::fmt::Debug for InputStreamDigester {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InputStreamDigester")
            .field("algorithm", &self.algorithm)
            .field("metadata_property", &self.metadata_property.name())
            .finish_non_exhaustive()
    }
}

impl InputStreamDigester {
    /// `new InputStreamDigester(algorithm, metadataKey, encoder)`: the
    /// `MessageDigest` algorithm, the full metadata key
    /// (`tk:digest:MD5`, `tk:digest:SHA-256:BASE32`) and the encoder of
    /// the value. An unknown algorithm fails when digesting, as Java.
    pub fn new(algorithm: &str, metadata_key: &str, encoder: Arc<dyn Encoder>) -> Self {
        let metadata_property = METADATA_KEY_PROPERTIES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(metadata_key.to_string())
            .or_insert_with(|| mint_property(metadata_key))
            .clone();
        InputStreamDigester {
            algorithm: algorithm.to_string(),
            metadata_property,
            encoder,
        }
    }

    /// `newMessageDigest()`: panics on an unknown algorithm (Java's
    /// `IllegalArgumentException` wrapping `NoSuchAlgorithmException`).
    fn new_message_digest(&self) -> MessageDigest {
        MessageDigest::get_instance(&self.algorithm).unwrap_or_else(|e| {
            panic!("java.security.NoSuchAlgorithmException: {e}");
        })
    }
}

impl Digester for InputStreamDigester {
    /// Rewind is enabled first (with the context's [`CacheMemoryBudget`])
    /// and the content held in memory where re-opening it would mean
    /// inflating it again; the stream is rewound after.
    fn digest(
        &self,
        tis: &mut TikaInputStream,
        metadata: &mut Metadata,
        context: &ParseContext,
    ) -> io::Result<()> {
        tis.enable_rewind_with(context.get_arc::<CacheMemoryBudget>())?;
        tis.try_retain_in_memory()?;
        let mut message_digest = self.new_message_digest();
        let mut buffer = [0u8; 8192];
        let mut total = 0u64;
        loop {
            let read = tis.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            message_digest.update(&buffer[..read]);
            total += read as u64;
        }
        set_content_length(total, metadata);
        metadata.set(
            &self.metadata_property,
            self.encoder.encode(&message_digest.digest()).as_str(),
        );
        tis.rewind()
    }

    /// Streams: every write goes straight into the digest.
    fn digest_sink(&self, _context: &ParseContext) -> io::Result<DigestSink<'_>> {
        Ok(DigestSink::new(StreamingSink {
            digester: self,
            message_digest: Some(self.new_message_digest()),
            total: 0,
        }))
    }
}

struct StreamingSink<'a> {
    digester: &'a InputStreamDigester,
    message_digest: Option<MessageDigest>,
    total: u64,
}

impl DigestSinkBody for StreamingSink<'_> {
    fn write(&mut self, buf: &[u8], _control: &mut SinkControl) -> io::Result<()> {
        if let Some(d) = &mut self.message_digest {
            d.update(buf);
        }
        self.total += buf.len() as u64;
        Ok(())
    }

    fn finish(&mut self, publish: Publish<'_>) -> io::Result<()> {
        let digest = self.message_digest.take();
        if let (Some((metadata, _)), Some(digest)) = (publish, digest) {
            set_content_length(self.total, metadata);
            metadata.set(
                &self.digester.metadata_property,
                self.digester.encoder.encode(&digest.digest()).as_str(),
            );
        }
        Ok(())
    }
}
