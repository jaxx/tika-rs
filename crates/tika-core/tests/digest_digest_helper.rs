// SPDX-License-Identifier: Apache-2.0

//! `DigestHelperTest`: the translate branch of `maybe_digest`, through a
//! test translator in the context (Java registers it as a service).

use std::io::{self, Read, Write};
use std::sync::{Arc, LazyLock};

use tika_core::digest::{self, Digester, DigesterFactory, InputStreamDigester};
use tika_core::extractor::{DefaultEmbeddedStreamTranslator, EmbeddedStreamTranslator};
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, Property, http_headers};
use tika_core::parser::ParseContext;

const MD5_KEY: &str = "tk:digest:MD5";
const SOURCE: &[u8] = b"hello, digest helper";
const TRANSLATED: &[u8] = b"HELLO, DIGEST HELPER";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `FailingTestTranslator.MODE`.
static MODE: LazyLock<Property> = LazyLock::new(|| Property::internal_text("test:translator-mode"));

/// `FailingTestTranslator`: translates when the metadata has a MODE:
/// `upper` upper-cases the bytes; `fail` writes half and fails; `silent`
/// claims the stream and writes nothing; `closes` writes everything and
/// then tries to end the stream (Java closes it; a Rust `Write` can only
/// be flushed).
struct FailingTestTranslator;

impl EmbeddedStreamTranslator for FailingTestTranslator {
    fn should_translate(
        &self,
        _tis: &mut TikaInputStream,
        metadata: &mut Metadata,
    ) -> io::Result<bool> {
        Ok(metadata.get(&MODE).is_some())
    }

    fn translate(
        &self,
        tis: &mut TikaInputStream,
        metadata: &mut Metadata,
        os: &mut dyn Write,
    ) -> io::Result<()> {
        let mode = metadata.get(&MODE).unwrap_or_default().to_string();
        if mode == "silent" {
            return Ok(());
        }
        let mut all = Vec::new();
        tis.read_to_end(&mut all)?;
        let fail = mode == "fail";
        let n = if fail { all.len() / 2 } else { all.len() };
        for b in &all[..n] {
            os.write_all(&[b.to_ascii_uppercase()])?;
        }
        if fail {
            return Err(io::Error::other("translator gave up half way"));
        }
        if mode == "closes" {
            os.flush()?;
        }
        Ok(())
    }
}

#[derive(Debug)]
struct Md5Factory;

impl DigesterFactory for Md5Factory {
    fn build(&self) -> Box<dyn Digester> {
        Box::new(InputStreamDigester::new("MD5", MD5_KEY, Arc::new(hex)))
    }
}

fn context_with_digester() -> ParseContext {
    let mut context = ParseContext::new();
    context.set(Some(Arc::new(Md5Factory) as Arc<dyn DigesterFactory>));
    context.set(Some(DefaultEmbeddedStreamTranslator::with_translators(
        vec![Arc::new(FailingTestTranslator)],
    )));
    context
}

fn md5_of(bytes: &[u8]) -> String {
    let mut m = Metadata::new();
    let mut tis = TikaInputStream::from_bytes(bytes.to_vec());
    InputStreamDigester::new("MD5", MD5_KEY, Arc::new(hex))
        .digest(&mut tis, &mut m, &ParseContext::new())
        .unwrap();
    m.get(MD5_KEY).unwrap().to_string()
}

fn source() -> TikaInputStream {
    TikaInputStream::from_bytes_with(SOURCE.to_vec(), &mut Metadata::new())
}

fn with_mode(mode: &str) -> Metadata {
    let mut metadata = Metadata::new();
    metadata.set(&MODE, mode);
    metadata
}

// Java: DigestHelperTest#testDigestIsOfTheTranslatedBytesAndStreamIsRewound
#[test]
fn test_digest_is_of_the_translated_bytes_and_stream_is_rewound() {
    let mut metadata = with_mode("upper");
    let mut tis = source();
    digest::maybe_digest(&mut tis, &mut metadata, &context_with_digester()).unwrap();
    assert_eq!(
        Some(md5_of(TRANSLATED).as_str()),
        metadata.get(MD5_KEY),
        "digest of what the translator wrote"
    );
    assert_eq!(0, tis.get_position(), "caller gets the stream back at 0");
    let mut all = Vec::new();
    tis.read_to_end(&mut all).unwrap();
    assert_eq!(SOURCE, &all[..], "and intact");
}

// Java: DigestHelperTest#testFailedTranslationPublishesNoDigest
#[test]
fn test_failed_translation_publishes_no_digest() {
    let mut metadata = with_mode("fail");
    let mut tis = source();
    let e = digest::maybe_digest(&mut tis, &mut metadata, &context_with_digester()).unwrap_err();
    assert_eq!("translator gave up half way", e.to_string());
    assert_eq!(
        None,
        metadata.get(MD5_KEY),
        "no digest of a partial translation"
    );
    assert_eq!(None, metadata.get(&http_headers::CONTENT_LENGTH));
    assert_eq!(0, tis.get_position(), "stream still rewound on failure");
}

// Java: DigestHelperTest#testNoTranslationDigestsTheStreamItself
#[test]
fn test_no_translation_digests_the_stream_itself() {
    let mut metadata = Metadata::new();
    let mut tis = source();
    digest::maybe_digest(&mut tis, &mut metadata, &context_with_digester()).unwrap();
    assert_eq!(Some(md5_of(SOURCE).as_str()), metadata.get(MD5_KEY));
}

// Java: DigestHelperTest#testTranslatorThatWritesNothingPublishesNoDigest
#[test]
fn test_translator_that_writes_nothing_publishes_no_digest() {
    let mut metadata = with_mode("silent");
    let mut tis = source();
    digest::maybe_digest(&mut tis, &mut metadata, &context_with_digester()).unwrap();
    assert_eq!(
        None,
        metadata.get(MD5_KEY),
        "no digest of the zero bytes it produced"
    );
    assert_eq!(None, metadata.get(&http_headers::CONTENT_LENGTH));
}

// Java: DigestHelperTest#testTranslatorClosingTheStreamStillDigestsWhatItWrote
#[test]
fn test_translator_closing_the_stream_still_digests_what_it_wrote() {
    let mut metadata = with_mode("closes");
    let mut tis = source();
    digest::maybe_digest(&mut tis, &mut metadata, &context_with_digester()).unwrap();
    assert_eq!(Some(md5_of(TRANSLATED).as_str()), metadata.get(MD5_KEY));
}

#[test]
fn without_a_translator_in_the_context_the_stream_is_digested() {
    let mut context = ParseContext::new();
    context.set(Some(Arc::new(Md5Factory) as Arc<dyn DigesterFactory>));
    let mut metadata = with_mode("upper");
    let mut tis = source();
    digest::maybe_digest(&mut tis, &mut metadata, &context).unwrap();
    assert_eq!(Some(md5_of(SOURCE).as_str()), metadata.get(MD5_KEY));
}
