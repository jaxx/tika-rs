// SPDX-License-Identifier: Apache-2.0

//! Port of `ParseHooksTest`. Java's `assertSame` on metadata objects
//! becomes a check of the copy's content (hooks receive copies of the
//! parent and the paged document).

use std::collections::BTreeSet;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex};

use tika_core::detect::Detector;
use tika_core::error::TikaError;
use tika_core::extractor::ParentMetadata;
use tika_core::extractor::embedded_document_util::get_embedded_document_extractor;
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties};
use tika_core::mime::MediaType;
use tika_core::parser::hook::{ParseHook, ParseHooks, Run};
use tika_core::parser::{AutoDetectParser, ParseContext, Parser, RecursiveParserWrapper};
use tika_core::sax::{
    BasicContentHandlerFactory, ContentHandler, DefaultHandler, HandlerType,
    RecursiveParserWrapperHandler, XhtmlContentHandler,
};

fn png() -> MediaType {
    MediaType::image("png").unwrap()
}

fn container() -> MediaType {
    MediaType::application("x-test-container").unwrap()
}

fn paged() -> MediaType {
    MediaType::application("x-test-paged").unwrap()
}

/// Detection by the declared type: these tests are about the seam, not the
/// detector.
#[derive(Debug)]
struct Declared;

impl Detector for Declared {
    fn detect(
        &self,
        _tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        _context: &ParseContext,
    ) -> io::Result<MediaType> {
        Ok(metadata
            .get(&http_headers::CONTENT_TYPE)
            .and_then(MediaType::parse)
            .unwrap())
    }
}

#[derive(Default)]
struct RecordingHook {
    events: Mutex<Vec<String>>,
    offered_parents: Mutex<Vec<Option<Metadata>>>,
    offered_bytes: Mutex<Vec<Vec<u8>>>,
    page_documents: Mutex<Vec<Metadata>>,
    page_parents: Mutex<Vec<Option<Metadata>>>,
    page_bytes: Mutex<Vec<String>>,
    /// `None`: the default `Set.of(PNG)`
    wanted: Option<Vec<MediaType>>,
    wants_pages: bool,
    fail_offer: bool,
    fail_start: bool,
}

impl RecordingHook {
    fn event(&self, e: impl Into<String>) {
        self.events.lock().unwrap().push(e.into());
    }

    fn events(&self) -> Vec<String> {
        self.events.lock().unwrap().clone()
    }
}

impl ParseHook for RecordingHook {
    fn start(&self, _root: &mut Metadata, _context: &mut ParseContext) -> Result<(), TikaError> {
        if self.fail_start {
            return Err(TikaError::tika("bad selection"));
        }
        self.event("start");
        Ok(())
    }

    fn wants(
        &self,
        type_: &MediaType,
        _metadata: &Metadata,
        _context: &mut ParseContext,
    ) -> Result<bool, TikaError> {
        Ok(match &self.wanted {
            None => *type_ == png(),
            Some(w) => w.contains(type_),
        })
    }

    fn offer(
        &self,
        type_: &MediaType,
        _metadata: &mut Metadata,
        parent: Option<&Metadata>,
        bytes: &Path,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        if self.fail_offer {
            return Err(io::Error::other("no").into());
        }
        self.event(format!("offer {type_}"));
        self.offered_parents.lock().unwrap().push(parent.cloned());
        self.offered_bytes
            .lock()
            .unwrap()
            .push(std::fs::read(bytes)?);
        Ok(())
    }

    fn wants_pages(
        &self,
        render_type: &MediaType,
        _document: &Metadata,
        _context: &mut ParseContext,
    ) -> Result<bool, TikaError> {
        self.event(format!("wantsPages {render_type}"));
        Ok(self.wants_pages)
    }

    fn offer_page(
        &self,
        _type: &MediaType,
        document: &Metadata,
        parent: Option<&Metadata>,
        page: i32,
        bytes: &Path,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        if self.fail_offer {
            return Err(io::Error::other("no page").into());
        }
        self.event(format!("page {page}"));
        self.page_documents.lock().unwrap().push(document.clone());
        self.page_parents.lock().unwrap().push(parent.cloned());
        self.page_bytes
            .lock()
            .unwrap()
            .push(std::fs::read_to_string(bytes)?);
        Ok(())
    }

    fn end(
        &self,
        _root: &mut Metadata,
        failed: bool,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        self.event(if failed { "end failed" } else { "end" });
        Ok(())
    }
}

/// A parser that renders two pages for the hooks, the way the PDF parser
/// does.
struct PagedParser;

impl Parser for PagedParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::from([paged()])
    }

    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let mut xhtml = XhtmlContentHandler::new(handler, metadata);
        xhtml.start_document()?;
        if let Some(hooks) = context.get_arc::<ParseHooks>()
            && hooks.wants_pages(&png(), metadata, context)?
        {
            for page in 1..=2 {
                let render = tempfile_path(page);
                std::fs::write(&render, format!("PAGE-{page}"))?;
                hooks.offer_page(&png(), page, &render, metadata, context);
                std::fs::remove_file(&render)?;
            }
        }
        xhtml.end_document()?;
        Ok(())
    }
}

fn tempfile_path(page: i32) -> std::path::PathBuf {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "page-{page}-{n}-{:?}.png",
        std::thread::current().id()
    ))
}

struct TypedParser {
    type_: MediaType,
    fail: bool,
}

impl Parser for TypedParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::from([self.type_.clone()])
    }

    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        if self.fail {
            return Err(TikaError::tika("broken"));
        }
        let mut xhtml = XhtmlContentHandler::new(handler, metadata);
        xhtml.start_document()?;
        xhtml.end_document()?;
        Ok(())
    }
}

/// A container whose one child is parsed through the embedded extractor.
struct ContainerParser {
    child_type: MediaType,
}

impl ContainerParser {
    fn new() -> Self {
        ContainerParser { child_type: png() }
    }
}

impl Parser for ContainerParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::from([container()])
    }

    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let mut xhtml = XhtmlContentHandler::new(handler, metadata);
        xhtml.start_document()?;
        let mut child = Metadata::new();
        child.set(
            &http_headers::CONTENT_TYPE,
            self.child_type.to_string().as_str(),
        );
        child.set(&tika_core_properties::EMBEDDED_RESOURCE_TYPE, "INLINE");
        let mut child_stream = TikaInputStream::from_bytes("PNG-BYTES");
        get_embedded_document_extractor(context).parse_embedded(
            &mut child_stream,
            &mut xhtml,
            &mut child,
            context,
            false,
        )?;
        xhtml.end_document()?;
        Ok(())
    }
}

fn parser(hook: &Arc<RecordingHook>, parsers: Vec<Arc<dyn Parser>>) -> AutoDetectParser {
    let mut adp = AutoDetectParser::with_detector_and_parsers(Arc::new(Declared), parsers);
    let hook: Arc<dyn ParseHook> = hook.clone();
    adp.set_parse_hooks(Some(Arc::new(ParseHooks::new(vec![hook]))));
    adp
}

fn typed(type_: &MediaType) -> Metadata {
    let mut m = Metadata::new();
    m.set(&http_headers::CONTENT_TYPE, type_.to_string().as_str());
    m
}

fn typed_parser(type_: MediaType, fail: bool) -> Arc<dyn Parser> {
    Arc::new(TypedParser { type_, fail })
}

fn content_type(m: &Metadata) -> Option<&str> {
    m.get(&http_headers::CONTENT_TYPE)
}

// Java: ParseHooksTest#testTopLevelDocumentIsOfferedBetweenStartAndEnd
#[test]
fn test_top_level_document_is_offered_between_start_and_end() {
    let hook = Arc::new(RecordingHook::default());
    let mut metadata = typed(&png());
    let mut context = ParseContext::new();
    let mut tis = TikaInputStream::from_bytes("PNG-BYTES");
    parser(&hook, vec![typed_parser(png(), false)])
        .parse(&mut tis, &mut DefaultHandler, &mut metadata, &mut context)
        .unwrap();
    assert_eq!(vec!["start", "offer image/png", "end"], hook.events());
    assert_eq!(b"PNG-BYTES".to_vec(), hook.offered_bytes.lock().unwrap()[0]);
    assert!(
        hook.offered_parents.lock().unwrap()[0].is_none(),
        "top level has no parent"
    );
    assert!(
        context.get::<ParseHooks>().is_none(),
        "hooks are unseeded after the parse"
    );
    assert!(context.get::<Run>().is_none());
}

// Java: ParseHooksTest#testEmbeddedDocumentIsOfferedOnceWithItsParent
#[test]
fn test_embedded_document_is_offered_once_with_its_parent() {
    for recursive in [false, true] {
        let hook = Arc::new(RecordingHook::default());
        let adp = parser(
            &hook,
            vec![Arc::new(ContainerParser::new()), typed_parser(png(), false)],
        );
        let mut root = typed(&container());
        let mut context = ParseContext::new();
        let mut tis = TikaInputStream::from_bytes("CONTAINER");
        if recursive {
            let mut handler = RecursiveParserWrapperHandler::new(Arc::new(
                BasicContentHandlerFactory::new(HandlerType::Text, -1),
            ));
            RecursiveParserWrapper::new(Arc::new(adp))
                .parse(&mut tis, &mut handler, &mut root, &mut context)
                .unwrap();
        } else {
            adp.parse(&mut tis, &mut DefaultHandler, &mut root, &mut context)
                .unwrap();
        }
        assert_eq!(
            vec!["start", "offer image/png", "end"],
            hook.events(),
            "recursive={recursive}: one offer for the child, none for the container"
        );
        let parents = hook.offered_parents.lock().unwrap();
        let parent = parents[0].as_ref().expect("the child has a parent");
        assert_eq!(
            Some(container().to_string().as_str()),
            content_type(parent),
            "recursive={recursive}: the child's parent is the root"
        );
    }
}

// Java: ParseHooksTest#testUnwantedTypeIsNotPinned
#[test]
fn test_unwanted_type_is_not_pinned() {
    let hook = Arc::new(RecordingHook {
        wanted: Some(Vec::new()),
        ..Default::default()
    });
    let mut tis = TikaInputStream::from_bytes("PNG-BYTES");
    parser(&hook, vec![typed_parser(png(), false)])
        .parse(
            &mut tis,
            &mut DefaultHandler,
            &mut typed(&png()),
            &mut ParseContext::new(),
        )
        .unwrap();
    assert_eq!(vec!["start", "end"], hook.events());
}

// Java: ParseHooksTest#testFailedParseEndsAsFailedAndOffersNothing
#[test]
fn test_failed_parse_ends_as_failed_and_offers_nothing() {
    let hook = Arc::new(RecordingHook::default());
    let mut tis = TikaInputStream::from_bytes("PNG-BYTES");
    let e = parser(&hook, vec![typed_parser(png(), true)])
        .parse(
            &mut tis,
            &mut DefaultHandler,
            &mut typed(&png()),
            &mut ParseContext::new(),
        )
        .unwrap_err();
    assert!(e.is_tika_exception(), "{e:?}");
    assert_eq!(vec!["start", "end failed"], hook.events());
}

// Java: ParseHooksTest#testOfferFailureIsAWarningNotAFailure
#[test]
fn test_offer_failure_is_a_warning_not_a_failure() {
    let hook = Arc::new(RecordingHook {
        fail_offer: true,
        ..Default::default()
    });
    let mut metadata = typed(&png());
    let mut tis = TikaInputStream::from_bytes("PNG-BYTES");
    parser(&hook, vec![typed_parser(png(), false)])
        .parse(
            &mut tis,
            &mut DefaultHandler,
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap();
    assert_eq!(vec!["start", "end"], hook.events());
    let warning = metadata
        .get(&tika_core_properties::TIKA_META_EXCEPTION_WARNING)
        .unwrap();
    assert!(warning.contains("no"), "{warning}");
}

// Java: ParseHooksTest#testStartFailureFailsTheParseAndRestoresTheContext
#[test]
fn test_start_failure_fails_the_parse_and_restores_the_context() {
    let hook = Arc::new(RecordingHook {
        fail_start: true,
        ..Default::default()
    });
    let mut context = ParseContext::new();
    let mut tis = TikaInputStream::from_bytes("PNG-BYTES");
    let e = parser(&hook, vec![typed_parser(png(), false)])
        .parse(
            &mut tis,
            &mut DefaultHandler,
            &mut typed(&png()),
            &mut context,
        )
        .unwrap_err();
    assert!(e.is_tika_exception(), "{e:?}");
    assert_eq!(vec!["end failed"], hook.events());
    assert!(context.get::<ParseHooks>().is_none());
    assert!(context.get::<Run>().is_none());
}

// Java: ParseHooksTest#testPagesAreOfferedWithTheirDocumentAndItsParent
#[test]
fn test_pages_are_offered_with_their_document_and_its_parent() {
    let hook = Arc::new(RecordingHook {
        wants_pages: true,
        wanted: Some(Vec::new()),
        ..Default::default()
    });
    let mut root = typed(&container());
    let mut context = ParseContext::new();
    let mut tis = TikaInputStream::from_bytes("CONTAINER");
    parser(
        &hook,
        vec![
            Arc::new(ContainerParser {
                child_type: paged(),
            }),
            Arc::new(PagedParser),
        ],
    )
    .parse(&mut tis, &mut DefaultHandler, &mut root, &mut context)
    .unwrap();
    assert_eq!(
        vec!["start", "wantsPages image/png", "page 1", "page 2", "end"],
        hook.events()
    );
    assert_eq!(vec!["PAGE-1", "PAGE-2"], *hook.page_bytes.lock().unwrap());
    let documents = hook.page_documents.lock().unwrap();
    assert_eq!(
        Some(paged().to_string().as_str()),
        content_type(&documents[0]),
        "the page belongs to the paged child"
    );
    assert_eq!(documents[0], documents[1]);
    let parents = hook.page_parents.lock().unwrap();
    assert_eq!(
        Some(container().to_string().as_str()),
        content_type(parents[0].as_ref().unwrap()),
        "and the child's parent rides along"
    );
}

// Java: ParseHooksTest#testNoPagesWhenNoHookWantsThem
#[test]
fn test_no_pages_when_no_hook_wants_them() {
    let hook = Arc::new(RecordingHook::default());
    let mut tis = TikaInputStream::from_bytes("PAGED");
    parser(&hook, vec![Arc::new(PagedParser)])
        .parse(
            &mut tis,
            &mut DefaultHandler,
            &mut typed(&paged()),
            &mut ParseContext::new(),
        )
        .unwrap();
    assert_eq!(vec!["start", "wantsPages image/png", "end"], hook.events());
}

// Java: ParseHooksTest#testPageOfferFailureIsAWarningOnTheDocument
#[test]
fn test_page_offer_failure_is_a_warning_on_the_document() {
    let hook = Arc::new(RecordingHook {
        wants_pages: true,
        fail_offer: true,
        ..Default::default()
    });
    let mut metadata = typed(&paged());
    let mut tis = TikaInputStream::from_bytes("PAGED");
    parser(&hook, vec![Arc::new(PagedParser)])
        .parse(
            &mut tis,
            &mut DefaultHandler,
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap();
    assert_eq!(vec!["start", "wantsPages image/png", "end"], hook.events());
    let warnings = metadata.get_values(&tika_core_properties::TIKA_META_EXCEPTION_WARNING);
    assert_eq!(2, warnings.len(), "{warnings:?}");
    assert!(
        warnings[0].contains("on page 1: no page"),
        "{}",
        warnings[0]
    );
}

// Java: ParseHooksTest#testNoHooksNoTrace
#[test]
fn test_no_hooks_no_trace() {
    let adp = AutoDetectParser::with_detector_and_parsers(
        Arc::new(Declared),
        vec![typed_parser(png(), false)],
    );
    let mut context = ParseContext::new();
    let mut tis = TikaInputStream::from_bytes("PNG-BYTES");
    adp.parse(
        &mut tis,
        &mut DefaultHandler,
        &mut typed(&png()),
        &mut context,
    )
    .unwrap();
    assert!(context.get::<ParseHooks>().is_none());
}

/// Reads `ParentMetadata` during the child's parse.
struct ParentSpy {
    seen: Mutex<Vec<Option<Metadata>>>,
}

impl Parser for ParentSpy {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::from([png()])
    }

    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let parent = context.get::<ParentMetadata>();
        self.seen
            .lock()
            .unwrap()
            .push(parent.map(|p| p.get_metadata().clone()));
        XhtmlContentHandler::new(handler, metadata).start_document()?;
        Ok(())
    }
}

// Java: ParseHooksTest#testParentMetadataIsLeftToTheWrapper
#[test]
fn test_parent_metadata_is_left_to_the_wrapper() {
    // the chunk lift reads ParentMetadata during a child's parse: the seam
    // must not shadow it
    let hook = Arc::new(RecordingHook::default());
    let spy = Arc::new(ParentSpy {
        seen: Mutex::new(Vec::new()),
    });
    let adp = parser(&hook, vec![Arc::new(ContainerParser::new()), spy.clone()]);
    let mut root = typed(&container());
    let mut tis = TikaInputStream::from_bytes("CONTAINER");
    let mut handler = RecursiveParserWrapperHandler::new(Arc::new(
        BasicContentHandlerFactory::new(HandlerType::Text, -1),
    ));
    RecursiveParserWrapper::new(Arc::new(adp))
        .parse(&mut tis, &mut handler, &mut root, &mut ParseContext::new())
        .unwrap();
    let seen = spy.seen.lock().unwrap();
    assert_eq!(1, seen.len());
    assert_eq!(
        Some(container().to_string().as_str()),
        content_type(seen[0].as_ref().unwrap()),
        "the picture's parent, not the picture"
    );
}

// ---- Run (no Java test of its own) ----

#[test]
fn run_tracks_open_documents_and_numbers_unnumbered_ones() {
    let run = Run::new();
    let mut root = Metadata::new();
    root.set(&tika_core_properties::RESOURCE_NAME_KEY, "root");
    let mut a = Metadata::new();
    a.set(&tika_core_properties::RESOURCE_NAME_KEY, "a");
    let mut b = Metadata::new();
    b.set(&tika_core_properties::EMBEDDED_ID_PATH, "/7");

    assert!(run.current().is_none());
    assert!(run.enter(&root).is_none());
    assert_eq!(Some(root.clone()), run.current());
    assert!(run.parent().is_none());
    assert_eq!(None, run.id_path(&root), "the top level has no id path");

    assert_eq!(Some(root.clone()), run.enter(&a));
    assert_eq!(Some("/1".to_string()), run.id_path(&a));
    assert_eq!(Some(root.clone()), run.parent());
    run.exit(&mut a);

    // the wrapper's numbering wins
    run.enter(&b);
    assert_eq!(Some("/7".to_string()), run.id_path(&b));
    run.exit(&mut b);
    assert_eq!(None, run.id_path(&b), "closed");

    let c = Metadata::new();
    run.enter(&c);
    assert_eq!(Some("/2".to_string()), run.id_path(&c));
}
