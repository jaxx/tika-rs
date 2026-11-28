// SPDX-License-Identifier: Apache-2.0

//! `GatedEnricherTest`, with the `MockEnricher` it gates.

use std::collections::BTreeSet;
use std::io::{self, Read};
use std::sync::{Arc, Mutex};

use tika_core::error::TikaError;
use tika_core::extractor::ParentMetadata;
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, tika_core_properties};
use tika_core::mime::MediaType;
use tika_core::parser::enricher::{
    ContentEnricher, GatedEnricher, ImageCheck, ImageProbe, SizeGatedEnricher, Verdict,
};
use tika_core::parser::inference::Engine;
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{ContentHandler, DefaultHandler, XhtmlContentHandler};

const IMAGE: [u8; 5] = [1, 2, 3, 4, 5];

const MARKER_KEY: &str = "mock-enricher";
const MARKER_TEXT: &str = "MOCK-ENRICHED-TEXT";

/// `MockEnricher`: an image/png enricher that marks the metadata and
/// writes a line of text; or, given a closure, runs that instead.
type ReadFn = dyn Fn(&mut TikaInputStream) + Send + Sync;

#[derive(Default)]
struct MockEnricher {
    parse: Option<Box<ReadFn>>,
}

impl Engine for MockEnricher {}
impl ContentEnricher for MockEnricher {}

impl Parser for MockEnricher {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::from([MediaType::image("png").unwrap()])
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        if let Some(parse) = &self.parse {
            parse(tis);
            return Ok(());
        }
        metadata.set_str(MARKER_KEY, "ENRICHED");
        let mut xhtml = XhtmlContentHandler::new(handler, metadata);
        xhtml.start_document()?;
        xhtml.characters_str(MARKER_TEXT)?;
        xhtml.end_document()?;
        Ok(())
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.mock.MockEnricher"
    }

    fn as_content_enricher(&self) -> Option<&dyn ContentEnricher> {
        Some(self)
    }
}

type Calls = Arc<Mutex<Vec<String>>>;

fn admitting(calls: &Calls, name: &'static str) -> Arc<dyn ImageCheck> {
    let calls = Arc::clone(calls);
    Arc::new(
        move |_: &mut ImageProbe<'_>, _: &Metadata, _: &ParseContext| {
            calls.lock().unwrap().push(name.to_string());
            Ok(Verdict::admit())
        },
    )
}

fn refusing(calls: &Calls, name: &'static str, reason: &'static str) -> Arc<dyn ImageCheck> {
    let calls = Arc::clone(calls);
    Arc::new(
        move |_: &mut ImageProbe<'_>, _: &Metadata, _: &ParseContext| {
            calls.lock().unwrap().push(name.to_string());
            Ok(Verdict::skip(reason))
        },
    )
}

fn mock() -> Arc<dyn Parser> {
    Arc::new(MockEnricher::default())
}

fn run(gate: &GatedEnricher, mut metadata: Metadata, context: &mut ParseContext) -> Metadata {
    let mut tis = TikaInputStream::from_bytes(IMAGE.to_vec());
    gate.parse(&mut tis, &mut DefaultHandler, &mut metadata, context)
        .unwrap();
    metadata
}

fn calls_of(calls: &Calls) -> Vec<String> {
    calls.lock().unwrap().clone()
}

// Java: GatedEnricherTest#testAllAdmitRunsTheEngine
#[test]
fn test_all_admit_runs_the_engine() {
    let calls: Calls = Arc::default();
    let gate = GatedEnricher::new(mock(), vec![admitting(&calls, "a"), admitting(&calls, "b")]);
    let m = run(&gate, Metadata::new(), &mut ParseContext::new());
    assert_eq!(vec!["a", "b"], calls_of(&calls));
    assert_eq!(Some("ENRICHED"), m.get(MARKER_KEY));
    assert_eq!(None, m.get(&*tika_core_properties::OCR_WARNINGS));
}

// Java: GatedEnricherTest#testFirstRefusalStopsTheChainAndTheEngine
#[test]
fn test_first_refusal_stops_the_chain_and_the_engine() {
    let calls: Calls = Arc::default();
    let gate = GatedEnricher::new(
        mock(),
        vec![
            admitting(&calls, "a"),
            refusing(&calls, "b", "blank"),
            admitting(&calls, "c"),
        ],
    );
    let m = run(&gate, Metadata::new(), &mut ParseContext::new());
    assert_eq!(vec!["a", "b"], calls_of(&calls));
    assert_eq!(None, m.get(MARKER_KEY));
    assert_eq!(
        Some("skipped:blank"),
        m.get(&*tika_core_properties::OCR_WARNINGS)
    );
}

// Java: GatedEnricherTest#testACheckThatFailsAdmits
#[test]
fn test_a_check_that_fails_admits() {
    let broken: Arc<dyn ImageCheck> =
        Arc::new(|_: &mut ImageProbe<'_>, _: &Metadata, _: &ParseContext| {
            Err(io::Error::other("unreadable"))
        });
    let crashing: Arc<dyn ImageCheck> = Arc::new(
        |_: &mut ImageProbe<'_>, _: &Metadata, _: &ParseContext| -> io::Result<Verdict> {
            panic!("bug")
        },
    );
    let gate = GatedEnricher::new(mock(), vec![broken, crashing]);
    let m = run(&gate, Metadata::new(), &mut ParseContext::new());
    assert_eq!(Some("ENRICHED"), m.get(MARKER_KEY));
}

// Java: GatedEnricherTest#testChecksShareTheBytesAndTheEngineStillReadsThem
#[test]
fn test_checks_share_the_bytes_and_the_engine_still_reads_them() {
    let seen: Arc<Mutex<Vec<Option<Vec<u8>>>>> = Arc::default();
    let check = |seen: &Arc<Mutex<Vec<Option<Vec<u8>>>>>| -> Arc<dyn ImageCheck> {
        let seen = Arc::clone(seen);
        Arc::new(
            move |image: &mut ImageProbe<'_>, _: &Metadata, _: &ParseContext| {
                let bytes = image.bytes()?.map(<[u8]>::to_vec);
                seen.lock().unwrap().push(bytes);
                Ok(Verdict::admit())
            },
        )
    };
    let engine_read: Arc<Mutex<Vec<u8>>> = Arc::default();
    let read = Arc::clone(&engine_read);
    let engine: Arc<dyn Parser> = Arc::new(MockEnricher {
        parse: Some(Box::new(move |tis| {
            tis.read_to_end(&mut read.lock().unwrap()).unwrap();
        })),
    });
    let gate = GatedEnricher::new(engine, vec![check(&seen), check(&seen)]);
    run(&gate, Metadata::new(), &mut ParseContext::new());
    let seen = seen.lock().unwrap();
    assert_eq!(Some(IMAGE.to_vec()), seen[0]);
    assert_eq!(Some(IMAGE.to_vec()), seen[1]);
    assert_eq!(IMAGE.to_vec(), *engine_read.lock().unwrap());
}

// Java: GatedEnricherTest#testMemoComputesOnce
#[test]
fn test_memo_computes_once() {
    let computed = Arc::new(Mutex::new(0));
    let counter = Arc::clone(&computed);
    let check: Arc<dyn ImageCheck> = Arc::new(
        move |image: &mut ImageProbe<'_>, _: &Metadata, _: &ParseContext| {
            for _ in 0..2 {
                image.memo("k", || {
                    let mut c = counter.lock().unwrap();
                    *c += 1;
                    Ok(*c)
                })?;
            }
            Ok(Verdict::admit())
        },
    );
    let gate = GatedEnricher::new(mock(), vec![check.clone(), check]);
    run(&gate, Metadata::new(), &mut ParseContext::new());
    assert_eq!(1, *computed.lock().unwrap());
}

// Java: GatedEnricherTest#testInlineImageFlagsItsParent
#[test]
fn test_inline_image_flags_its_parent() {
    let mut parent = Metadata::new();
    let mut context = ParseContext::new();
    context.set(Some(ParentMetadata::new(parent.clone())));
    let mut child = Metadata::new();
    child.set(&tika_core_properties::EMBEDDED_RESOURCE_TYPE, "INLINE");
    let gate = GatedEnricher::new(mock(), vec![refusing(&Calls::default(), "x", "blank")]);
    let child = run(&gate, child, &mut context);
    assert_eq!(
        Some("skipped:blank"),
        child.get(&*tika_core_properties::OCR_WARNINGS)
    );
    // the parent's owner applies what was queued for it
    context
        .get::<ParentMetadata>()
        .unwrap()
        .apply_writes(&mut parent);
    assert_eq!(
        Some("skipped:blank"),
        parent.get(&*tika_core_properties::OCR_WARNINGS)
    );
}

// Java: GatedEnricherTest#testAnImageThatIsNotInlineLeavesTheParentAlone
#[test]
fn test_an_image_that_is_not_inline_leaves_the_parent_alone() {
    let mut parent = Metadata::new();
    let mut context = ParseContext::new();
    context.set(Some(ParentMetadata::new(parent.clone())));
    let gate = GatedEnricher::new(mock(), vec![refusing(&Calls::default(), "x", "blank")]);
    run(&gate, Metadata::new(), &mut context);
    context
        .get::<ParentMetadata>()
        .unwrap()
        .apply_writes(&mut parent);
    assert_eq!(None, parent.get(&*tika_core_properties::OCR_WARNINGS));
}

#[test]
fn decorations() {
    let calls = Calls::default();
    let gate = GatedEnricher::new(mock(), vec![admitting(&calls, "a"), admitting(&calls, "b")]);
    assert_eq!(Some("Gated (2 checks)"), gate.decoration_name());
    assert_eq!(2, gate.get_checks().len());
    assert!(tika_core::parser::is_enricher(&gate));
    let sized = SizeGatedEnricher::new(mock(), 10, 20);
    assert_eq!(Some("Size-gated (10x20)"), sized.decoration_name());
    assert_eq!((10, 20), (sized.get_min_width(), sized.get_min_height()));
}

#[test]
fn size_gated_enricher_skips_a_small_image() {
    let sized = SizeGatedEnricher::new(mock(), 10, 10);
    let mut small = Metadata::new();
    small.set_int(&tika_core::metadata::tiff::IMAGE_WIDTH, 5);
    let mut tis = TikaInputStream::from_bytes(IMAGE.to_vec());
    sized
        .parse(
            &mut tis,
            &mut DefaultHandler,
            &mut small,
            &mut ParseContext::new(),
        )
        .unwrap();
    assert_eq!(None, small.get(MARKER_KEY));
    let mut unknown = Metadata::new();
    sized
        .parse(
            &mut tis,
            &mut DefaultHandler,
            &mut unknown,
            &mut ParseContext::new(),
        )
        .unwrap();
    assert_eq!(Some("ENRICHED"), unknown.get(MARKER_KEY));
}
