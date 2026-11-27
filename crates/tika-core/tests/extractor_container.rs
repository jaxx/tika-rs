// SPDX-License-Identifier: Apache-2.0

//! `ParserContainerExtractor`, `DefaultEmbeddedStreamTranslator`,
//! `SkipEmbeddedDocumentSelector` and `UnpackSelector`. Java tests these
//! only in the parser modules (with real container formats), so these are
//! Rust-side checks over a toy container format.

use std::collections::BTreeSet;
use std::io::{self, Read};
use std::sync::{Arc, Mutex};

use tika_core::detect::Detector;
use tika_core::error::TikaError;
use tika_core::extractor::embedded_document_util::get_embedded_document_extractor;
use tika_core::extractor::{
    ACCEPT_ALL, ContainerExtractor, DefaultEmbeddedStreamTranslator, DocumentSelector,
    EmbeddedResourceHandler, EmbeddedStreamTranslator, ParserContainerExtractor,
    ParsingEmbeddedDocumentExtractor, SkipEmbeddedDocumentSelector, UnpackSelector,
};
use tika_core::io::TikaInputStream;
use tika_core::java::io::InputStream;
use tika_core::metadata::{Metadata, tika_core_properties};
use tika_core::mime::MediaType;
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::ContentHandler;

// ---- a toy container format ----
//
// A container is `TC:` followed by `name=body` entries separated by `;`,
// with `~` standing for `;` and `^` for `=` one level down (so a nested
// container's entries survive the outer split).

fn container_type() -> MediaType {
    MediaType::application("x-tc").unwrap()
}

fn text_type() -> MediaType {
    MediaType::parse("text/plain").unwrap()
}

fn read_all(tis: &mut TikaInputStream) -> Vec<u8> {
    let mut bytes = Vec::new();
    tis.read_to_end(&mut bytes).unwrap();
    bytes
}

#[derive(Debug)]
struct ToyDetector;

impl Detector for ToyDetector {
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        _metadata: &mut Metadata,
        _context: &ParseContext,
    ) -> io::Result<MediaType> {
        let tis = tis.unwrap();
        tis.mark(3);
        let mut head = [0u8; 3];
        let n = tis.read(&mut head)?;
        tis.reset()?;
        Ok(if &head[..n] == b"TC:" {
            container_type()
        } else {
            text_type()
        })
    }
}

/// Hands each entry of a toy container to the context's embedded document
/// extractor, as a real container parser does; anything else has no
/// entries.
struct ToyContainerParser {
    fail_with_sax: bool,
}

impl Parser for ToyContainerParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::from([container_type()])
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        _metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        if self.fail_with_sax {
            return Err(TikaError::sax("bad events"));
        }
        let bytes = read_all(tis);
        let Some(body) = bytes.strip_prefix(b"TC:") else {
            return Ok(());
        };
        let body = String::from_utf8(body.to_vec()).unwrap();
        let extractor = get_embedded_document_extractor(context);
        for entry in body.split(';').filter(|e| !e.is_empty()) {
            let (name, data) = entry.split_once('=').unwrap();
            let data = data.replace('~', ";").replace('^', "=");
            let mut metadata = Metadata::new();
            metadata.set(&tika_core_properties::RESOURCE_NAME_KEY, name);
            if extractor.should_parse_embedded(&metadata, context)? {
                let mut child = TikaInputStream::from_bytes(data.into_bytes());
                extractor.parse_embedded(&mut child, handler, &mut metadata, context, true)?;
            }
        }
        Ok(())
    }
}

const OUTER: &str = "TC:a.txt=hello;inner.tc=TC:b.txt^world~c.txt^again";

fn toy_extractor() -> Arc<ParserContainerExtractor> {
    Arc::new(ParserContainerExtractor::with(
        Arc::new(ToyContainerParser {
            fail_with_sax: false,
        }),
        Arc::new(ToyDetector),
    ))
}

/// One handled resource: name, type, bytes.
type Seen = (Option<String>, MediaType, Vec<u8>);

/// `TikaTest.TrackingHandler` plus the bytes (`ByteCopyingHandler`).
#[derive(Default)]
struct Tracking {
    seen: Mutex<Vec<Seen>>,
}

impl EmbeddedResourceHandler for Tracking {
    fn handle(
        &self,
        filename: Option<&str>,
        media_type: &MediaType,
        tis: &mut TikaInputStream,
        _context: &ParseContext,
    ) {
        tis.mark(usize::MAX);
        let bytes = read_all(tis);
        tis.reset().unwrap();
        self.seen
            .lock()
            .unwrap()
            .push((filename.map(str::to_string), media_type.clone(), bytes));
    }
}

impl Tracking {
    fn names(&self) -> Vec<String> {
        let seen = self.seen.lock().unwrap();
        seen.iter().map(|(n, _, _)| n.clone().unwrap()).collect()
    }
}

#[test]
fn is_supported_asks_the_detector_and_the_parser() {
    let extractor = toy_extractor();
    let context = ParseContext::new();
    assert!(
        extractor
            .is_supported(&mut TikaInputStream::from_bytes(OUTER), &context)
            .unwrap()
    );
    assert!(
        !extractor
            .is_supported(&mut TikaInputStream::from_bytes("hello"), &context)
            .unwrap()
    );
}

#[test]
fn extract_without_recursion_lists_the_top_level_resources() {
    let tracking = Arc::new(Tracking::default());
    let mut context = ParseContext::new();
    toy_extractor()
        .extract(
            &mut TikaInputStream::from_bytes(OUTER),
            None,
            tracking.clone(),
            &mut context,
        )
        .unwrap();
    let seen = tracking.seen.lock().unwrap();
    assert_eq!(2, seen.len());
    assert_eq!(
        (Some("a.txt".to_string()), text_type(), b"hello".to_vec()),
        seen[0]
    );
    assert_eq!(Some("inner.tc".to_string()), seen[1].0);
    assert_eq!(container_type(), seen[1].1);
    assert_eq!(b"TC:b.txt=world;c.txt=again".to_vec(), seen[1].2);
}

#[test]
fn extract_with_recursion_descends_into_nested_containers() {
    let tracking = Arc::new(Tracking::default());
    let mut context = ParseContext::new();
    let extractor = toy_extractor();
    extractor
        .extract(
            &mut TikaInputStream::from_bytes(OUTER),
            Some(extractor.clone()),
            tracking.clone(),
            &mut context,
        )
        .unwrap();
    // each resource is handled (from a file copy), then extracted itself
    assert_eq!(
        vec!["a.txt", "inner.tc", "b.txt", "c.txt"],
        tracking.names()
    );
    let seen = tracking.seen.lock().unwrap();
    assert_eq!(b"again".to_vec(), seen[3].2);
}

#[test]
fn extract_leaves_a_stateful_recursive_parser_in_the_context() {
    let mut context = ParseContext::new();
    toy_extractor()
        .extract(
            &mut TikaInputStream::from_bytes("plain"),
            None,
            Arc::new(Tracking::default()),
            &mut context,
        )
        .unwrap();
    let parser = context.get::<Arc<dyn Parser>>().unwrap();
    assert_eq!(
        "org.apache.tika.extractor.ParserContainerExtractor$RecursiveParser",
        parser.class_name()
    );
    assert!(parser.is_stateful());
    assert_eq!(
        BTreeSet::from([container_type()]),
        parser.get_supported_types(&context)
    );
}

#[test]
fn a_sax_exception_becomes_a_tika_exception() {
    let extractor = ParserContainerExtractor::with(
        Arc::new(ToyContainerParser {
            fail_with_sax: true,
        }),
        Arc::new(ToyDetector),
    );
    let e = extractor
        .extract(
            &mut TikaInputStream::from_bytes(OUTER),
            None,
            Arc::new(Tracking::default()),
            &mut ParseContext::new(),
        )
        .unwrap_err();
    assert!(e.is_tika_exception(), "{e:?}");
    assert!(!e.is_sax_exception(), "{e:?}");
    assert_eq!("Unexpected SAX exception", e.to_string());
}

#[test]
fn the_default_extractor_handles_plain_documents() {
    // AutoDetectParser and DefaultDetector: no container parser in
    // tika-core, so nothing is embedded
    let tracking = Arc::new(Tracking::default());
    let extractor = ParserContainerExtractor::new();
    let mut context = ParseContext::new();
    assert!(
        !extractor
            .is_supported(&mut TikaInputStream::from_bytes("hello"), &context)
            .unwrap()
    );
    extractor
        .extract(
            &mut TikaInputStream::from_bytes("hello"),
            None,
            tracking.clone(),
            &mut context,
        )
        .unwrap();
    assert!(tracking.names().is_empty());
}

// ---- SkipEmbeddedDocumentSelector ----

#[test]
fn skip_embedded_document_selector_selects_nothing() {
    assert!(!SkipEmbeddedDocumentSelector.select(&Metadata::new()));
    let mut context = ParseContext::new();
    let selector: Arc<dyn DocumentSelector> = Arc::new(SkipEmbeddedDocumentSelector);
    context.set(Some(selector));
    assert!(
        !ParsingEmbeddedDocumentExtractor::instance()
            .should_parse_embedded(&Metadata::new(), &context)
            .unwrap()
    );

    // and so a container extraction sees no resources
    let tracking = Arc::new(Tracking::default());
    toy_extractor()
        .extract(
            &mut TikaInputStream::from_bytes(OUTER),
            None,
            tracking.clone(),
            &mut context,
        )
        .unwrap();
    assert!(tracking.names().is_empty());
}

// ---- UnpackSelector ----

struct OnlyNamed(&'static str);

impl UnpackSelector for OnlyNamed {
    fn select(&self, metadata: &Metadata) -> bool {
        metadata.get(&tika_core_properties::RESOURCE_NAME_KEY) == Some(self.0)
    }
}

#[test]
fn unpack_selectors() {
    let metadata = Metadata::new();
    let context = ParseContext::new();
    assert!(ACCEPT_ALL.select(&metadata));
    assert!(ACCEPT_ALL.select_in(&metadata, &context));
    // the context variant defaults to the plain one
    let only = OnlyNamed("x");
    let mut named = Metadata::new();
    named.set(&tika_core_properties::RESOURCE_NAME_KEY, "x");
    assert!(only.select_in(&named, &context));
    assert!(!only.select_in(&metadata, &context));
}

// ---- DefaultEmbeddedStreamTranslator ----

/// Upper-cases streams whose resource name has the given suffix.
struct Upper {
    suffix: &'static str,
    calls: Arc<Mutex<Vec<&'static str>>>,
    name: &'static str,
}

impl EmbeddedStreamTranslator for Upper {
    fn should_translate(
        &self,
        _tis: &mut TikaInputStream,
        metadata: &mut Metadata,
    ) -> io::Result<bool> {
        self.calls.lock().unwrap().push(self.name);
        Ok(metadata
            .get(&tika_core_properties::RESOURCE_NAME_KEY)
            .is_some_and(|n| n.ends_with(self.suffix)))
    }

    fn translate(
        &self,
        tis: &mut TikaInputStream,
        _metadata: &mut Metadata,
        os: &mut dyn io::Write,
    ) -> io::Result<()> {
        let bytes = read_all(tis);
        write!(os, "{}:", self.name)?;
        os.write_all(&bytes.to_ascii_uppercase())
    }

    fn class_name(&self) -> &'static str {
        self.name
    }
}

#[test]
fn default_translator_asks_in_class_name_order_and_first_match_translates() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let upper = |suffix, name| -> Arc<dyn EmbeddedStreamTranslator> {
        Arc::new(Upper {
            suffix,
            calls: calls.clone(),
            name,
        })
    };
    // a Tika class sorts after the others
    let translator = DefaultEmbeddedStreamTranslator::with_translators(vec![
        upper(".bin", "tika_x::Ole"),
        upper(".bin", "com.b.Other"),
        upper(".doc", "com.a.Doc"),
    ]);
    let order: Vec<_> = translator
        .translators()
        .iter()
        .map(|t| t.class_name())
        .collect();
    assert_eq!(vec!["com.a.Doc", "com.b.Other", "tika_x::Ole"], order);

    let mut metadata = Metadata::new();
    metadata.set(&tika_core_properties::RESOURCE_NAME_KEY, "x.bin");
    let mut tis = TikaInputStream::from_bytes("abc");
    assert!(
        translator
            .should_translate(&mut tis, &mut metadata)
            .unwrap()
    );
    let mut out = Vec::new();
    translator
        .translate(&mut tis, &mut metadata, &mut out)
        .unwrap();
    assert_eq!(b"com.b.Other:ABC".to_vec(), out);

    // none wants it: false, and nothing is written
    metadata.set(&tika_core_properties::RESOURCE_NAME_KEY, "x.txt");
    calls.lock().unwrap().clear();
    assert!(
        !translator
            .should_translate(&mut tis, &mut metadata)
            .unwrap()
    );
    assert_eq!(3, calls.lock().unwrap().len());
    let mut out = Vec::new();
    translator
        .translate(
            &mut TikaInputStream::from_bytes("abc"),
            &mut metadata,
            &mut out,
        )
        .unwrap();
    assert!(out.is_empty());

    let empty = DefaultEmbeddedStreamTranslator::new();
    assert!(!empty.should_translate(&mut tis, &mut metadata).unwrap());
}
