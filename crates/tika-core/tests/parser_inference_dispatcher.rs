// SPDX-License-Identifier: Apache-2.0

//! Port of `InferenceDispatcherTest`. Java's `assertSame` on metadata
//! becomes `Arc::ptr_eq` between a unit's handles (target, parent,
//! destination) and a check of their content; the root and the
//! wrapper's kept copies are checked after the flush wrote them back.
//! Java reads the package-private `State`; the tests use
//! `InferenceDispatcher::buffered`.

mod common;

use std::collections::{BTreeSet, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use common::TempDir;
use tika_core::detect::Detector;
use tika_core::error::TikaError;
use tika_core::extractor::EmbeddedMetadataLookup;
use tika_core::extractor::embedded_document_util::get_embedded_document_extractor;
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, http_headers, tiff, tika_core_properties};
use tika_core::mime::MediaType;
use tika_core::parser::hook::{ParseHook, ParseHooks};
use tika_core::parser::inference::{
    Bound, Engine, InferenceBinding, InferenceDispatcher, InferenceSelection, InferenceTask,
    InferenceUnit, InputKind, MAX_MEDIA_UNITS, MediaConfig, Modality, SharedMetadata, lock,
};
use tika_core::parser::{AutoDetectParser, ParseContext, Parser, RecursiveParserWrapper};
use tika_core::sax::{
    AbstractRecursiveParserWrapperHandler, BasicContentHandlerFactory, ContentHandler,
    DefaultHandler, HandlerType, RecursiveHandlerBase, RecursiveParserWrapperHandler,
    XhtmlContentHandler,
};

fn png() -> MediaType {
    MediaType::image("png").unwrap()
}

fn container() -> MediaType {
    MediaType::application("x-test-container").unwrap()
}

fn inner() -> MediaType {
    MediaType::image("x-test-inner").unwrap()
}

struct RecordingEngine;

impl Engine for RecordingEngine {}

/// Records units and their bytes; bytes are only readable during the run.
#[derive(Default)]
struct RecordingTask {
    runs: Mutex<Vec<Vec<InferenceUnit>>>,
    bytes: Mutex<Vec<Vec<Vec<u8>>>>,
}

impl RecordingTask {
    fn runs(&self) -> Vec<Vec<InferenceUnit>> {
        self.runs.lock().unwrap().clone()
    }

    fn bytes(&self) -> Vec<Vec<Vec<u8>>> {
        self.bytes.lock().unwrap().clone()
    }
}

impl InferenceTask for RecordingTask {
    fn run(
        &self,
        _binding: &InferenceBinding,
        units: &[InferenceUnit],
        _engine: &dyn Engine,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        self.runs.lock().unwrap().push(units.to_vec());
        let read = units
            .iter()
            .map(InferenceUnit::get_bytes)
            .collect::<io::Result<Vec<_>>>()?;
        self.bytes.lock().unwrap().push(read);
        Ok(())
    }
}

/// Writes a mark on each unit's destination, so the tests can see where
/// the results land.
struct Marking;

impl InferenceTask for Marking {
    fn run(
        &self,
        _binding: &InferenceBinding,
        units: &[InferenceUnit],
        _engine: &dyn Engine,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        for unit in units {
            lock(unit.get_destination()).add_str("mark", "x");
        }
        Ok(())
    }
}

/// A stub parser for a type: emits an empty document.
struct TypedParser(MediaType);

impl Parser for TypedParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::from([self.0.clone()])
    }

    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let mut xhtml = XhtmlContentHandler::new(handler, metadata);
        xhtml.start_document()?;
        xhtml.end_document()?;
        Ok(())
    }
}

/// A container parsed through the embedded extractor: "CONTAINER" holds
/// one inline PNG; "NESTED" holds a "CONTAINER" of the inner type as an
/// attachment, like a zip holding a docx with a picture. The inner type
/// is an image type so the attachment is offered too.
struct ContainerParser(MediaType);

impl Parser for ContainerParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::from([self.0.clone()])
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let mut xhtml = XhtmlContentHandler::new(handler, metadata);
        xhtml.start_document()?;
        let mut all = Vec::new();
        io::Read::read_to_end(tis, &mut all)?;
        let (t, kind, name, bytes) = if all == b"NESTED" {
            (inner(), "ATTACHMENT", "inner.docx", "CONTAINER")
        } else {
            (png(), "INLINE", "image1.png", "PNG-BYTES")
        };
        let mut child = Metadata::new();
        child.set(&http_headers::CONTENT_TYPE, t.to_string().as_str());
        child.set(&tika_core_properties::EMBEDDED_RESOURCE_TYPE, kind);
        child.set(&tika_core_properties::RESOURCE_NAME_KEY, name);
        let mut child_stream = TikaInputStream::from_bytes(bytes);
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

fn binding(
    id: &str,
    kind: InputKind,
    include: Option<BTreeSet<MediaType>>,
    max_chunks: i32,
) -> InferenceBinding {
    InferenceBinding::builder(id, "engine", kind)
        .include(include)
        .max_chunks(max_chunks)
        .build()
}

fn bound(binding: InferenceBinding, task: Arc<dyn InferenceTask>) -> Bound {
    Bound::new(binding, Arc::new(RecordingEngine), vec![task])
}

fn set(types: &[MediaType]) -> Option<BTreeSet<MediaType>> {
    Some(types.iter().cloned().collect())
}

/// `file(bytes)`: a new file in the test's temp directory.
fn file(tmp: &TempDir, bytes: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let p = tmp
        .path()
        .join(format!("unit{}.bin", N.fetch_add(1, Ordering::SeqCst)));
    std::fs::write(&p, bytes).unwrap();
    p
}

/// Offers as an embedded document: a parent, so the dispatcher copies
/// the bytes.
fn offer(
    tmp: &TempDir,
    dispatcher: &InferenceDispatcher,
    type_: &MediaType,
    bytes: &str,
    context: &mut ParseContext,
) -> PathBuf {
    let source = file(tmp, bytes);
    dispatcher
        .offer_input(
            InputKind::Images,
            type_,
            &Metadata::new(),
            Some(&Metadata::new()),
            &source,
            context,
        )
        .unwrap();
    source
}

fn held(dispatcher: &InferenceDispatcher, context: &ParseContext, id: &str) -> PathBuf {
    dispatcher.buffered(context, id)[0]
        .get_path()
        .unwrap()
        .to_path_buf()
}

fn warnings(m: &Metadata) -> String {
    m.get_values(&tika_core_properties::TIKA_META_EXCEPTION_WARNING)
        .join(" ")
}

fn name(m: &SharedMetadata) -> Option<String> {
    lock(m)
        .get(&tika_core_properties::RESOURCE_NAME_KEY)
        .map(str::to_string)
}

fn marks(m: &Metadata) -> Vec<String> {
    m.get_values("mark").to_vec()
}

// Java: InferenceDispatcherTest#testBufferPerBindingAndBudget
#[test]
fn test_buffer_per_binding_and_budget() {
    let tmp = TempDir::new();
    let png_task = Arc::new(RecordingTask::default());
    let jpeg_task = Arc::new(RecordingTask::default());
    let jpeg = MediaType::image("jpeg").unwrap();
    let gif = MediaType::image("gif").unwrap();
    let dispatcher = InferenceDispatcher::new(vec![
        bound(
            binding("png", InputKind::Images, set(&[png()]), 1),
            png_task.clone(),
        ),
        bound(
            binding(
                "jpeg",
                InputKind::Images,
                set(std::slice::from_ref(&jpeg)),
                -1,
            ),
            jpeg_task.clone(),
        ),
    ]);
    let mut context = ParseContext::new();
    let mut wants = |kind, t: &MediaType| dispatcher.wants_input(kind, t, &mut context).unwrap();
    assert!(wants(InputKind::Images, &png()));
    assert!(!wants(InputKind::Pages, &png()));
    assert!(!wants(InputKind::Images, &gif));
    let source = offer(&tmp, &dispatcher, &png(), "a", &mut context);
    offer(&tmp, &dispatcher, &png(), "b", &mut context);
    offer(&tmp, &dispatcher, &jpeg, "c", &mut context);
    offer(&tmp, &dispatcher, &gif, "d", &mut context);
    assert!(png_task.runs().is_empty(), "nothing runs before the flush");
    let held = held(&dispatcher, &context, "png");
    assert!(held.exists(), "the dispatcher owns a copy until the flush");
    assert_ne!(source, held, "an embedded document's bytes are copied");
    let mut root = Metadata::new();
    dispatcher.flush(&mut root, &mut context).unwrap();
    assert_eq!(1, png_task.runs().len());
    assert_eq!(
        1,
        png_task.runs()[0].len(),
        "maxChunks 1 keeps the first unit"
    );
    assert_eq!(b"a".to_vec(), png_task.bytes()[0][0]);
    assert_eq!(1, jpeg_task.runs()[0].len());
    assert!(warnings(&root).contains("skipped 1 units"));
    assert!(
        !InferenceDispatcher::has_buffer(&context),
        "the buffer is cleared"
    );
    assert!(!held.exists(), "and its files are gone");
    assert!(
        source.exists(),
        "the source was never the dispatcher's to delete"
    );
    dispatcher.flush(&mut root, &mut context).unwrap();
    assert_eq!(
        1,
        png_task.runs().len(),
        "a second flush has nothing to run"
    );
}

struct OverLimit;

impl InferenceTask for OverLimit {
    fn run(
        &self,
        _binding: &InferenceBinding,
        _units: &[InferenceUnit],
        _engine: &dyn Engine,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        Err(TikaError::temp_limit_reached(1))
    }
}

// Java: InferenceDispatcherTest#testTempLimitInATaskFailsTheFlush
#[test]
fn test_temp_limit_in_a_task_fails_the_flush() {
    let tmp = TempDir::new();
    let dispatcher = InferenceDispatcher::new(vec![bound(
        binding("png", InputKind::Images, set(&[png()]), -1),
        Arc::new(OverLimit),
    )]);
    let mut context = ParseContext::new();
    offer(&tmp, &dispatcher, &png(), "a", &mut context);
    let held = held(&dispatcher, &context, "png");
    let e = dispatcher
        .flush(&mut Metadata::new(), &mut context)
        .unwrap_err();
    assert!(matches!(e, TikaError::TempLimitReached { .. }), "{e:?}");
    assert!(!held.exists(), "the buffer's files are gone");
}

// Java: InferenceDispatcherTest#testTinyImagesAreNotOffered
#[test]
fn test_tiny_images_are_not_offered() {
    let tmp = TempDir::new();
    let task = Arc::new(RecordingTask::default());
    let dispatcher = InferenceDispatcher::new(vec![bound(
        binding("png", InputKind::Images, set(&[png()]), -1),
        task.clone(),
    )]);
    let mut context = ParseContext::new();
    let parent = Metadata::new();
    let mut spacer = Metadata::new();
    spacer.set_int(&tiff::IMAGE_WIDTH, 600);
    spacer.set_int(&tiff::IMAGE_LENGTH, 1);
    let mut picture = Metadata::new();
    picture.set_int(&tiff::IMAGE_WIDTH, 2);
    picture.set_int(&tiff::IMAGE_LENGTH, 2);
    for (target, bytes) in [(&spacer, "a"), (&picture, "b"), (&Metadata::new(), "c")] {
        let source = file(&tmp, bytes);
        dispatcher
            .offer_input(
                InputKind::Images,
                &png(),
                target,
                Some(&parent),
                &source,
                &mut context,
            )
            .unwrap();
    }
    dispatcher
        .flush(&mut Metadata::new(), &mut context)
        .unwrap();
    assert_eq!(
        2,
        task.runs()[0].len(),
        "the 2 x 2 picture and the one of unknown size"
    );
    let tall = InferenceBinding::builder("tall", "engine", InputKind::Images)
        .include(set(&[png()]))
        .min_size(0, 100)
        .build();
    assert!(
        !tall.accepts_target(InputKind::Images, Some(&png()), Some(&picture)),
        "shorter than 100"
    );
    assert!(
        tall.accepts_target(InputKind::Images, Some(&png()), Some(&Metadata::new())),
        "unknown size passes"
    );
}

// Java: InferenceDispatcherTest#testTopLevelBytesAreReferencedNotCopied
#[test]
fn test_top_level_bytes_are_referenced_not_copied() {
    let tmp = TempDir::new();
    let task = Arc::new(RecordingTask::default());
    let dispatcher = InferenceDispatcher::new(vec![
        bound(binding("png", InputKind::Images, None, -1), task.clone()),
        bound(binding("pages", InputKind::Pages, None, -1), task.clone()),
    ]);
    let mut context = ParseContext::new();
    let source = file(&tmp, "top");
    dispatcher
        .offer_input(
            InputKind::Images,
            &png(),
            &Metadata::new(),
            None,
            &source,
            &mut context,
        )
        .unwrap();
    let unit = dispatcher.buffered(&context, "png")[0].clone();
    assert_eq!(Some(source.as_path()), unit.get_path());
    let render = file(&tmp, "page");
    dispatcher
        .offer_page(&png(), &Metadata::new(), None, 1, &render, &mut context)
        .unwrap();
    let page = dispatcher.buffered(&context, "pages")[0].clone();
    assert_ne!(
        Some(render.as_path()),
        page.get_path(),
        "a page render is the renderer's file: copied"
    );
    dispatcher
        .flush(&mut Metadata::new(), &mut context)
        .unwrap();
    assert_eq!(b"top".to_vec(), task.bytes()[0][0]);
    assert!(
        source.exists(),
        "referenced, so not deleted with the buffer"
    );
    assert!(!page.get_path().unwrap().exists());
}

fn selecting(enabled: bool, bindings: &[&str]) -> ParseContext {
    let mut selection = InferenceSelection::new();
    selection.set_enabled(enabled);
    selection.set_bindings(Some(bindings.iter().map(|s| s.to_string()).collect()));
    let mut context = ParseContext::new();
    context.set(Some(selection));
    context
}

// Java: InferenceDispatcherTest#testSelectionAndMaxBytes
#[test]
fn test_selection_and_max_bytes() {
    let tmp = TempDir::new();
    let png_task = Arc::new(RecordingTask::default());
    let small_task = Arc::new(RecordingTask::default());
    let dispatcher = InferenceDispatcher::new(vec![
        bound(
            binding("png", InputKind::Images, None, -1),
            png_task.clone(),
        ),
        bound(
            InferenceBinding::builder("small", "engine", InputKind::Images)
                .max_bytes(2)
                .build(),
            small_task.clone(),
        ),
    ]);
    let mut off = selecting(false, &[]);
    assert!(
        !dispatcher
            .wants_input(InputKind::Images, &png(), &mut off)
            .unwrap()
    );
    let mut some = selecting(true, &["small"]);
    offer(&tmp, &dispatcher, &png(), "abc", &mut some);
    offer(&tmp, &dispatcher, &png(), "ab", &mut some);
    dispatcher.flush(&mut Metadata::new(), &mut some).unwrap();
    assert!(png_task.runs().is_empty(), "not selected for this request");
    assert_eq!(
        1,
        small_task.runs()[0].len(),
        "maxBytes 2 drops the 3-byte unit"
    );
    let mut unknown = selecting(true, &["nope"]);
    let e = dispatcher
        .wants_input(InputKind::Images, &png(), &mut unknown)
        .unwrap_err();
    assert!(e.is_tika_exception());
    // the configured ids in Java's HashSet order
    assert_eq!(
        "\"inference\" in parse-context names binding \"nope\", which is not configured; \
         configured: [small, png]",
        e.to_string()
    );
}

/// A handler that kept a copy of one embedded document, the way the
/// wrapper does.
#[derive(Debug)]
struct KeepingHandler {
    base: RecursiveHandlerBase,
    kept: Mutex<Metadata>,
}

impl KeepingHandler {
    fn new(id_path: &str) -> Self {
        let mut kept = Metadata::new();
        kept.set(&tika_core_properties::EMBEDDED_ID_PATH, id_path);
        kept.set_str("kept", "yes");
        KeepingHandler {
            base: RecursiveHandlerBase::new(Arc::new(BasicContentHandlerFactory::new(
                HandlerType::Text,
                -1,
            ))),
            kept: Mutex::new(kept),
        }
    }
}

impl AbstractRecursiveParserWrapperHandler for KeepingHandler {
    fn base(&self) -> &RecursiveHandlerBase {
        &self.base
    }

    fn get_embedded_metadata(&self, id_path: &str) -> Option<Metadata> {
        let kept = self.kept.lock().unwrap();
        (kept.get(&tika_core_properties::EMBEDDED_ID_PATH) == Some(id_path)).then(|| kept.clone())
    }

    fn replace_embedded_metadata(&self, id_path: &str, metadata: Metadata) -> bool {
        let mut kept = self.kept.lock().unwrap();
        let hit = kept.get(&tika_core_properties::EMBEDDED_ID_PATH) == Some(id_path);
        if hit {
            *kept = metadata;
        }
        hit
    }
}

fn recording_and_marking(id: &str, kind: InputKind, task: Arc<RecordingTask>) -> Bound {
    Bound::new(
        binding(id, kind, None, -1),
        Arc::new(RecordingEngine),
        vec![task, Arc::new(Marking)],
    )
}

// Java: InferenceDispatcherTest#testFlushWritesToTheKeptMetadata
#[test]
fn test_flush_writes_to_the_kept_metadata() {
    let tmp = TempDir::new();
    let task = Arc::new(RecordingTask::default());
    let dispatcher = InferenceDispatcher::new(vec![recording_and_marking(
        "png",
        InputKind::Images,
        task.clone(),
    )]);
    let handler = Arc::new(KeepingHandler::new("/1"));
    let mut context = ParseContext::new();
    context.set(Some(EmbeddedMetadataLookup::new(handler.clone())));
    let mut live_parent = Metadata::new();
    live_parent.set(&tika_core_properties::EMBEDDED_ID_PATH, "/1");
    let mut live_child = Metadata::new();
    live_child.set(&tika_core_properties::EMBEDDED_ID_PATH, "/1/2");
    live_child.set_str("live", "child");
    let source = file(&tmp, "x");
    dispatcher
        .offer_input(
            InputKind::Images,
            &png(),
            &live_child,
            Some(&live_parent),
            &source,
            &mut context,
        )
        .unwrap();
    dispatcher
        .flush(&mut Metadata::new(), &mut context)
        .unwrap();
    let unit = &task.runs()[0][0];
    assert_eq!(
        Some("yes"),
        lock(unit.get_parent().unwrap()).get("kept"),
        "the parent the wrapper kept, not the live one"
    );
    assert_eq!(
        Some("child"),
        lock(unit.get_target()).get("live"),
        "nothing kept for the child: the live object"
    );
    assert!(
        Arc::ptr_eq(unit.get_target(), unit.get_destination()),
        "untyped: not lifted"
    );
    assert_eq!(Some("/1/2"), unit.get_target_id_path());
    assert!(
        handler.kept.lock().unwrap().get("mark").is_none(),
        "the kept parent was not the destination"
    );
}

/// Detection by the declared type: these tests are about the hook, not
/// the detector.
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

fn hooked(dispatcher: InferenceDispatcher, parsers: Vec<Arc<dyn Parser>>) -> AutoDetectParser {
    let mut adp = AutoDetectParser::with_detector_and_parsers(Arc::new(Declared), parsers);
    let hook: Arc<dyn ParseHook> = Arc::new(dispatcher);
    adp.set_parse_hooks(Some(Arc::new(ParseHooks::new(vec![hook]))));
    adp
}

fn png_dispatcher(task: Arc<RecordingTask>) -> InferenceDispatcher {
    InferenceDispatcher::new(vec![recording_and_marking("png", InputKind::Images, task)])
}

fn typed(type_: &MediaType) -> Metadata {
    let mut m = Metadata::new();
    m.set(&http_headers::CONTENT_TYPE, type_.to_string().as_str());
    m
}

fn containers() -> Vec<Arc<dyn Parser>> {
    vec![
        Arc::new(ContainerParser(container())),
        Arc::new(ContainerParser(inner())),
        Arc::new(TypedParser(png())),
    ]
}

fn wrapper_handler() -> RecursiveParserWrapperHandler {
    RecursiveParserWrapperHandler::new(Arc::new(BasicContentHandlerFactory::new(
        HandlerType::Text,
        -1,
    )))
}

// Java: InferenceDispatcherTest#testUnknownSelectionFailsTheTopLevelParse
#[test]
fn test_unknown_selection_fails_the_top_level_parse() {
    let parser = hooked(
        png_dispatcher(Arc::new(RecordingTask::default())),
        vec![Arc::new(TypedParser(png()))],
    );
    let mut context = selecting(true, &["typo"]);
    let mut metadata = Metadata::new();
    metadata.set(&http_headers::CONTENT_TYPE, "text/plain");
    let mut tis = TikaInputStream::from_bytes("not an image");
    let e = parser
        .parse(&mut tis, &mut DefaultHandler, &mut metadata, &mut context)
        .unwrap_err();
    assert!(
        e.is_tika_exception(),
        "fails at the top of the parse, before any document is offered: {e:?}"
    );
}

// Java: InferenceDispatcherTest#testNestedChildOutsideTheWrapperGetsItsParent
#[test]
fn test_nested_child_outside_the_wrapper_gets_its_parent() {
    let task = Arc::new(RecordingTask::default());
    let parser = hooked(png_dispatcher(task.clone()), containers());
    let mut root = typed(&container());
    let mut context = ParseContext::new();
    let mut tis = TikaInputStream::from_bytes("CONTAINER");
    parser
        .parse(&mut tis, &mut DefaultHandler, &mut root, &mut context)
        .unwrap();
    assert_eq!(1, task.runs().len());
    let unit = &task.runs()[0][0];
    let parent = unit.get_parent().unwrap();
    assert!(
        Arc::ptr_eq(parent, unit.get_destination()),
        "the parent is named in every mode, not only under the wrapper"
    );
    assert_eq!(
        Some(container().to_string().as_str()),
        lock(parent).get(&http_headers::CONTENT_TYPE)
    );
    assert_eq!(
        vec!["x"],
        marks(&root),
        "one output object: results land on it"
    );
    assert_eq!(
        Some("/1"),
        unit.get_target_id_path(),
        "numbered as the wrapper would have"
    );
    assert_eq!(None, unit.get_parent_id_path());
    assert!(
        context.get::<ParseHooks>().is_none(),
        "seeding is undone at the top level"
    );
}

// Java: InferenceDispatcherTest#testDeepChildOutsideTheWrapperLandsOnTheRoot
#[test]
fn test_deep_child_outside_the_wrapper_lands_on_the_root() {
    let task = Arc::new(RecordingTask::default());
    let parser = hooked(png_dispatcher(task.clone()), containers());
    let mut root = typed(&container());
    let mut tis = TikaInputStream::from_bytes("NESTED");
    parser
        .parse(
            &mut tis,
            &mut DefaultHandler,
            &mut root,
            &mut ParseContext::new(),
        )
        .unwrap();
    let units = &task.runs()[0];
    assert_eq!(2, units.len(), "the picture and the attachment");
    let unit = &units[0];
    assert_eq!(Some("image1.png".into()), name(unit.get_target()));
    assert_eq!(Some("inner.docx".into()), name(unit.get_parent().unwrap()));
    assert!(unit.is_lifted());
    assert_eq!(Some("/1/2"), unit.get_target_id_path());
    assert_eq!(Some("/1"), unit.get_parent_id_path());
    let attachment = &units[1];
    assert!(
        Arc::ptr_eq(unit.get_destination(), attachment.get_destination()),
        "an attachment too: there is nowhere else"
    );
    assert!(attachment.is_lifted());
    assert_eq!(Some("/1"), attachment.get_target_id_path());
    assert_eq!(vec!["x", "x"], marks(&root), "both landed on the root");
}

// Java: InferenceDispatcherTest#testAttachmentUnderTheWrapperKeepsItsOwn
#[test]
fn test_attachment_under_the_wrapper_keeps_its_own() {
    let task = Arc::new(RecordingTask::default());
    let parser = hooked(png_dispatcher(task.clone()), containers());
    let mut root = typed(&container());
    let mut handler = wrapper_handler();
    let mut tis = TikaInputStream::from_bytes("NESTED");
    RecursiveParserWrapper::new(Arc::new(parser))
        .parse(&mut tis, &mut handler, &mut root, &mut ParseContext::new())
        .unwrap();
    assert_eq!(3, handler.get_metadata_list().len());
    let by_name: HashMap<String, InferenceUnit> = task.runs()[0]
        .iter()
        .map(|u| (name(u.get_target()).unwrap(), u.clone()))
        .collect();
    let picture = &by_name["image1.png"];
    let attachment = &by_name["inner.docx"];
    assert!(!attachment.is_lifted(), "the attachment's kept copy");
    assert_eq!(
        Some("/1"),
        lock(attachment.get_destination()).get(&tika_core_properties::EMBEDDED_ID_PATH)
    );
    assert!(
        Arc::ptr_eq(attachment.get_destination(), picture.get_destination()),
        "lifted onto the docx it is part of"
    );
    assert!(picture.is_lifted());
    assert_eq!(Some("/1/2"), picture.get_target_id_path());
    let kept_docx = handler.get_embedded_metadata("/1").unwrap();
    assert_eq!(
        vec!["x", "x"],
        marks(&kept_docx),
        "written to the copy the wrapper kept"
    );
    assert!(marks(&root).is_empty());
}

// Java: InferenceDispatcherTest#testOffersAndFlushesAtTopLevel
#[test]
fn test_offers_and_flushes_at_top_level() {
    let task = Arc::new(RecordingTask::default());
    let parser = hooked(
        png_dispatcher(task.clone()),
        vec![Arc::new(TypedParser(png()))],
    );
    let mut metadata = typed(&png());
    let mut tis = TikaInputStream::from_bytes("PNG-BYTES");
    parser
        .parse(
            &mut tis,
            &mut DefaultHandler,
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap();
    assert_eq!(1, task.runs().len());
    let unit = &task.runs()[0][0];
    assert_eq!(b"PNG-BYTES".to_vec(), task.bytes()[0][0]);
    assert!(Arc::ptr_eq(unit.get_target(), unit.get_destination()));
    assert_eq!(vec!["x"], marks(&metadata), "the target is the metadata");
    assert!(unit.get_parent().is_none());
}

// Java: InferenceDispatcherTest#testNestedChildCarriesItsParent
#[test]
fn test_nested_child_carries_its_parent() {
    let task = Arc::new(RecordingTask::default());
    let parser = hooked(png_dispatcher(task.clone()), containers());
    let mut root = typed(&container());
    let mut handler = wrapper_handler();
    let mut tis = TikaInputStream::from_bytes("CONTAINER");
    RecursiveParserWrapper::new(Arc::new(parser))
        .parse(&mut tis, &mut handler, &mut root, &mut ParseContext::new())
        .unwrap();
    assert_eq!(
        1,
        task.runs().len(),
        "flushed once, at the end of the top-level parse"
    );
    let unit = &task.runs()[0][0];
    assert_eq!(b"PNG-BYTES".to_vec(), task.bytes()[0][0]);
    assert_eq!(Some("image1.png".into()), name(unit.get_target()));
    let parent = unit.get_parent().unwrap();
    assert!(
        Arc::ptr_eq(parent, unit.get_destination()),
        "inline: lifted onto its parent"
    );
    assert_eq!(
        Some(container().to_string().as_str()),
        lock(parent).get(&http_headers::CONTENT_TYPE)
    );
    let list = handler.get_metadata_list();
    assert_eq!(2, list.len());
    assert_eq!(
        vec!["x"],
        marks(&list[0]),
        "on the root the wrapper returns"
    );
}

// Java: InferenceDispatcherTest#testPagesComeFromTheRendererOnly
#[test]
fn test_pages_come_from_the_renderer_only() {
    let tmp = TempDir::new();
    let page_task = Arc::new(RecordingTask::default());
    let image_task = Arc::new(RecordingTask::default());
    let dispatcher = InferenceDispatcher::new(vec![
        bound(
            binding("pages", InputKind::Pages, None, 1),
            page_task.clone(),
        ),
        bound(
            binding("images", InputKind::Images, None, -1),
            image_task.clone(),
        ),
    ]);
    let mut context = ParseContext::new();
    let mut pdf = Metadata::new();
    pdf.set_str("doc", "pdf");
    assert!(dispatcher.wants_pages(&png(), &pdf, &mut context).unwrap());
    let mut rendering = Metadata::new();
    rendering.set(&tika_core_properties::EMBEDDED_RESOURCE_TYPE, "RENDERING");
    assert!(
        !ParseHook::wants(&dispatcher, &png(), &rendering, &mut context).unwrap(),
        "a render emitted as an embedded document is a page, not an image"
    );
    let mut inline = Metadata::new();
    inline.set(&tika_core_properties::EMBEDDED_RESOURCE_TYPE, "INLINE");
    assert!(ParseHook::wants(&dispatcher, &png(), &inline, &mut context).unwrap());
    for (page, bytes) in [(1, "p1"), (2, "p2")] {
        let render = file(&tmp, bytes);
        dispatcher
            .offer_page(&png(), &pdf, None, page, &render, &mut context)
            .unwrap();
    }
    let render = file(&tmp, "r");
    ParseHook::offer(
        &dispatcher,
        &png(),
        &mut rendering,
        Some(&pdf),
        &render,
        &mut context,
    )
    .unwrap();
    let mut root = Metadata::new();
    dispatcher.flush(&mut root, &mut context).unwrap();
    assert_eq!(1, page_task.runs().len());
    let units = &page_task.runs()[0];
    assert_eq!(1, units.len(), "maxChunks 1 is one page");
    assert_eq!(InputKind::Pages, units[0].get_kind());
    assert_eq!(1, units[0].get_page());
    // Java: assertSame(pdf, target). A unit offered without a parent is
    // the top-level document's, so outside the wrapper its target is the
    // root the flush was given (Java tells by object identity; here `pdf`
    // stands in for the root).
    assert!(Arc::ptr_eq(
        units[0].get_target(),
        units[0].get_destination()
    ));
    assert!(!units[0].is_lifted());
    assert_eq!(b"p1".to_vec(), page_task.bytes()[0][0]);
    assert!(
        image_task.runs().is_empty(),
        "the rendering child reached no IMAGES binding"
    );
    assert!(warnings(&root).contains("pages over maxChunks: skipped 1 units"));
}

// Java: InferenceDispatcherTest#testNoPagesBindingWantsNoPages
#[test]
fn test_no_pages_binding_wants_no_pages() {
    let dispatcher = png_dispatcher(Arc::new(RecordingTask::default()));
    assert!(
        !dispatcher
            .wants_pages(&png(), &Metadata::new(), &mut ParseContext::new())
            .unwrap()
    );
}

// Java: InferenceDispatcherTest#testFailedParseRunsNothingAndCleansUp
#[test]
fn test_failed_parse_runs_nothing_and_cleans_up() {
    let tmp = TempDir::new();
    let task = Arc::new(RecordingTask::default());
    let dispatcher = png_dispatcher(task.clone());
    let mut context = ParseContext::new();
    offer(&tmp, &dispatcher, &png(), "a", &mut context);
    let held = held(&dispatcher, &context, "png");
    dispatcher
        .end(&mut Metadata::new(), true, &mut context)
        .unwrap();
    assert!(
        task.runs().is_empty(),
        "a failed document costs no engine call"
    );
    assert!(!held.exists());
    assert!(!InferenceDispatcher::has_buffer(&context));
}

fn media(id: &str, modality: Modality) -> tika_core::parser::inference::InferenceBindingBuilder {
    InferenceBinding::builder(id, "engine", InputKind::Media).modality(Some(modality))
}

fn offer_media(
    dispatcher: &InferenceDispatcher,
    type_: &MediaType,
    path: &Path,
    context: &mut ParseContext,
) {
    ParseHook::offer(
        dispatcher,
        type_,
        &mut Metadata::new(),
        Some(&Metadata::new()),
        path,
        context,
    )
    .unwrap();
}

// Java: InferenceDispatcherTest#testMediaIsNotSizeGatedAtTheOffer
#[test]
fn test_media_is_not_size_gated_at_the_offer() {
    let tmp = TempDir::new();
    let task = Arc::new(RecordingTask::default());
    let dispatcher = InferenceDispatcher::new(vec![bound(
        media("v", Modality::Visual).max_bytes(2).build(),
        task.clone(),
    )]);
    let mut context = ParseContext::new();
    let mp4 = MediaType::video("mp4").unwrap();
    assert!(ParseHook::wants(&dispatcher, &mp4, &Metadata::new(), &mut context).unwrap());
    offer_media(
        &dispatcher,
        &mp4,
        &file(&tmp, "more than two"),
        &mut context,
    );
    dispatcher
        .flush(&mut Metadata::new(), &mut context)
        .unwrap();
    assert_eq!(1, task.runs().len());
    assert_eq!(
        1,
        task.runs()[0].len(),
        "maxBytes does not drop a media file"
    );
    // a playlist is text that names other files; it is never a media unit
    let playlist = MediaType::audio("x-mpegurl").unwrap();
    assert!(!ParseHook::wants(&dispatcher, &playlist, &Metadata::new(), &mut context).unwrap());
    let of = |s: &str| InputKind::of(MediaType::parse(s).as_ref());
    assert_eq!(None, of("application/vnd.apple.mpegurl"));
    assert_eq!(None, of("audio/x-scpls"));
    assert_eq!(None, of("video/vnd.mpegurl"));
    assert_eq!(None, of("application/xspf+xml"));
    assert_eq!(Some(InputKind::Media), of("audio/mpeg"));
}

// Java: InferenceDispatcherTest#testMediaMaxChunksIsNotAUnitCap
#[test]
fn test_media_max_chunks_is_not_a_unit_cap() {
    let tmp = TempDir::new();
    let task = Arc::new(RecordingTask::default());
    let dispatcher = InferenceDispatcher::new(vec![bound(
        media("v", Modality::Audio).max_chunks(1).build(),
        task.clone(),
    )]);
    let mut context = ParseContext::new();
    let mp3 = MediaType::audio("mpeg").unwrap();
    for i in 0..3 {
        let clip = file(&tmp, &format!("clip {i}"));
        offer_media(&dispatcher, &mp3, &clip, &mut context);
    }
    dispatcher
        .flush(&mut Metadata::new(), &mut context)
        .unwrap();
    assert_eq!(
        3,
        task.runs()[0].len(),
        "maxChunks caps segments per file, not files"
    );
}

// Java: InferenceDispatcherTest#testMediaUnitsAreBoundedPerTree
#[test]
fn test_media_units_are_bounded_per_tree() {
    let tmp = TempDir::new();
    let task = Arc::new(RecordingTask::default());
    let dispatcher = InferenceDispatcher::new(vec![bound(
        media("v", Modality::Audio).build(),
        task.clone(),
    )]);
    let mut context = ParseContext::new();
    let mp3 = MediaType::audio("mpeg").unwrap();
    let clip = file(&tmp, "clip");
    for _ in 0..MAX_MEDIA_UNITS + 5 {
        offer_media(&dispatcher, &mp3, &clip, &mut context);
    }
    let mut root = Metadata::new();
    dispatcher.flush(&mut root, &mut context).unwrap();
    assert_eq!(MAX_MEDIA_UNITS, task.runs()[0].len());
    assert!(
        warnings(&root).contains("media files"),
        "the drop is reported on the root"
    );
}

// Java: InferenceDispatcherTest#testMediaConfigValidation
#[test]
fn test_media_config_validation() {
    let mut config = MediaConfig::new();
    config.initialize().unwrap();
    config.get_segment_mut().set_overlap(-1);
    assert!(config.initialize().is_err(), "negative overlap");
    config.get_segment_mut().set_overlap(30);
    assert!(config.initialize().is_err(), "overlap >= seconds");
    config.get_segment_mut().set_overlap(0);
    config.get_segment_mut().set_seconds(0);
    assert!(config.initialize().is_err(), "no window");
    config.get_segment_mut().set_seconds(10);
    config.set_max_segments(0);
    assert_eq!(
        "media.maxSegments must be -1 (no limit) or positive, not 0",
        config.initialize().unwrap_err().to_string(),
        "0 embeds nothing"
    );
    config.set_max_segments(-2);
    assert!(config.initialize().is_err());
    config.set_max_segments(-1);
    config.initialize().unwrap();
}
