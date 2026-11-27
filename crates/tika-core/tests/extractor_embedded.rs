// SPDX-License-Identifier: Apache-2.0

//! Ports of `BareContextEmbeddedSkipTest`, `EmbeddedContentLengthTest`,
//! `ParsingEmbeddedDocumentExtractorTimeoutTest` and an adapted
//! `EmbeddedDepthLimitTest` (without `RecursiveParserWrapper`), plus the
//! extractor's markup, failure handling and selection rules.

use std::collections::BTreeSet;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use tika_core::config::{EmbeddedLimits, ParseTimeout, TimeoutLimits};
use tika_core::detect::NoOpDetector;
use tika_core::error::{EmbeddedLimitType, TikaError};
use tika_core::extractor::embedded_document_util::{
    get_detector, get_embedded_document_extractor, try_to_find_existing_leaf_parser,
};
use tika_core::extractor::{
    DocumentSelector, EmbeddedDocumentExtractor, ParsingEmbeddedDocumentExtractor,
};
use tika_core::io::TikaInputStream;
use tika_core::java::io::{ByteArrayInputStream, FilenameFilter};
use tika_core::metadata::{Metadata, http_headers, tika_core_properties};
use tika_core::mime::{MediaType, MediaTypeRegistry, OCTET_STREAM, TEXT_PLAIN};
use tika_core::parser::{
    CompositeParser, EmptyParser, ParseContext, ParseRecord, Parser, ParserDecorator,
};
use tika_core::sax::{
    BodyContentHandler, ContentHandler, DefaultHandler, SaxOutputConfig, ToXmlContentHandler,
    XHTML, XhtmlContentHandler,
};

fn extractor() -> Arc<dyn EmbeddedDocumentExtractor> {
    ParsingEmbeddedDocumentExtractor::instance()
}

/// A parser built from a closure (Java's anonymous `Parser`s).
struct FnParser<F>(F);

impl<F> Parser for FnParser<F>
where
    F: Fn(
            &mut TikaInputStream,
            &mut dyn ContentHandler,
            &mut Metadata,
            &mut ParseContext,
        ) -> Result<(), TikaError>
        + Send
        + Sync,
{
    fn get_supported_types(&self, _c: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::from([TEXT_PLAIN.clone()])
    }
    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        (self.0)(tis, handler, metadata, context)
    }
}

fn with_parser<F>(context: &mut ParseContext, f: F)
where
    F: Fn(
            &mut TikaInputStream,
            &mut dyn ContentHandler,
            &mut Metadata,
            &mut ParseContext,
        ) -> Result<(), TikaError>
        + Send
        + Sync
        + 'static,
{
    context.set::<Arc<dyn Parser>>(Some(Arc::new(FnParser(f))));
}

// ---- BareContextEmbeddedSkipTest ----

// Java: BareContextEmbeddedSkipTest#bareContextGetsTheStatelessSingleton
#[test]
fn bare_context_gets_the_stateless_singleton() {
    let context = ParseContext::new();
    assert!(Arc::ptr_eq(
        &ParsingEmbeddedDocumentExtractor::instance(),
        &get_embedded_document_extractor(&context)
    ));
}

// Java: BareContextEmbeddedSkipTest#bareContextSkipsEmbeddedContentWithoutInstallingAParser
#[test]
fn bare_context_skips_embedded_content_without_installing_a_parser() {
    let mut context = ParseContext::new();
    let extractor = get_embedded_document_extractor(&context);
    let mut metadata = Metadata::new();
    let mut handler = BodyContentHandler::default();
    let mut tis = TikaInputStream::from_bytes(b"this text must not appear in the output".to_vec());
    extractor
        .parse_embedded(&mut tis, &mut handler, &mut metadata, &mut context, false)
        .unwrap();
    assert_eq!("", handler.as_string().trim());
    assert!(context.get::<Arc<dyn Parser>>().is_none());
}

// Java: BareContextEmbeddedSkipTest#bareContextGetsNoOpDetectorNotAnSpiDiscoveredOne
#[test]
fn bare_context_gets_no_op_detector_not_an_spi_discovered_one() {
    let context = ParseContext::new();
    let detector = get_detector(&context);
    assert!(Arc::ptr_eq(&NoOpDetector::instance(), &detector));
    let mut tis = TikaInputStream::from_bytes(vec![0xFF, 0xD8, 0xFF, 0xE0]);
    assert_eq!(
        *OCTET_STREAM,
        detector
            .detect(Some(&mut tis), &mut Metadata::new(), &context)
            .unwrap()
    );
}

// ---- EmbeddedContentLengthTest ----

const CONTENT: &[u8] = b"0123456789";

fn parse_bare(tis: &mut TikaInputStream, metadata: &mut Metadata) {
    let mut context = ParseContext::new();
    get_embedded_document_extractor(&context)
        .parse_embedded(
            tis,
            &mut BodyContentHandler::default(),
            metadata,
            &mut context,
            false,
        )
        .unwrap();
}

// Java: EmbeddedContentLengthTest#testTheLengthComesFromTheStream
#[test]
fn test_the_length_comes_from_the_stream() {
    let mut metadata = Metadata::new();
    parse_bare(
        &mut TikaInputStream::from_bytes(CONTENT.to_vec()),
        &mut metadata,
    );
    assert_eq!(Some("10"), metadata.get(&http_headers::CONTENT_LENGTH));
}

// Java: EmbeddedContentLengthTest#testADeclaredLengthIsKept
#[test]
fn test_a_declared_length_is_kept() {
    let mut metadata = Metadata::new();
    metadata.set(&http_headers::CONTENT_LENGTH, "7");
    parse_bare(
        &mut TikaInputStream::from_bytes(CONTENT.to_vec()),
        &mut metadata,
    );
    assert_eq!(Some("7"), metadata.get(&http_headers::CONTENT_LENGTH));
}

// Java: EmbeddedContentLengthTest#testAStreamOfUnknownLengthIsNotMeasured
#[test]
fn test_a_stream_of_unknown_length_is_not_measured() {
    let mut metadata = Metadata::new();
    let mut tis = TikaInputStream::from_stream(ByteArrayInputStream::new(CONTENT), None, None);
    parse_bare(&mut tis, &mut metadata);
    assert_eq!(None, metadata.get(&http_headers::CONTENT_LENGTH));
}

// ---- ParsingEmbeddedDocumentExtractorTimeoutTest ----

fn tis() -> TikaInputStream {
    TikaInputStream::from_bytes(vec![1, 2, 3])
}

fn context_with_budget(total: i64) -> ParseContext {
    let mut context = ParseContext::new();
    let record = ParseRecord::new_instance(Some(&context));
    context.set(Some(record));
    context.set(Some(ParseTimeout::start(&TimeoutLimits::new(total, total))));
    context
}

fn record(context: &ParseContext) -> ParseRecord {
    context.get::<ParseRecord>().unwrap().clone()
}

// Java: ParsingEmbeddedDocumentExtractorTimeoutTest#testChildTimeoutIsRecordedAndSiblingsContinue
#[test]
fn test_child_timeout_is_recorded_and_siblings_continue() {
    let mut context = context_with_budget(60_000);
    let calls = Arc::new(AtomicUsize::new(0));
    let c = Arc::clone(&calls);
    with_parser(&mut context, move |_, _, _, _| {
        if c.fetch_add(1, Ordering::Relaxed) == 0 {
            return Err(TikaError::timeout_with("op timed out", 1000, 1000));
        }
        Ok(())
    });
    let extractor = extractor();
    extractor
        .parse_embedded(
            &mut tis(),
            &mut DefaultHandler,
            &mut Metadata::new(),
            &mut context,
            false,
        )
        .unwrap();
    let record = record(&context);
    record.with_exceptions(|es| {
        assert_eq!(
            1,
            es.len(),
            "the child timeout should be recorded as an exception"
        );
        assert!(matches!(es[0], TikaError::Timeout { .. }));
    });
    assert!(!record.is_task_deadline_reached());

    extractor
        .parse_embedded(
            &mut tis(),
            &mut DefaultHandler,
            &mut Metadata::new(),
            &mut context,
            false,
        )
        .unwrap();
    assert_eq!(
        2,
        calls.load(Ordering::Relaxed),
        "the second sibling must still be parsed"
    );
    assert_eq!(1, record.with_exceptions(<[TikaError]>::len));
}

// Java: ParsingEmbeddedDocumentExtractorTimeoutTest#testChildTimeoutMessageReportsRequestedAndGranted
#[test]
fn test_child_timeout_message_reports_requested_and_granted() {
    let clipped = TikaError::timeout_with("timed out", 5000, 1200);
    assert!(clipped.is_clipped_by_remaining());
    assert!(clipped.to_string().contains("task remaining"));
    let exhausted = TikaError::timeout_with("timed out", 5000, 5000);
    assert!(!exhausted.is_clipped_by_remaining());
    assert!(exhausted.to_string().contains("budget exhausted"));
}

// Java: ParsingEmbeddedDocumentExtractorTimeoutTest#testDeadlineExhaustedSkipsRemainingChildrenCleanly
#[test]
fn test_deadline_exhausted_skips_remaining_children_cleanly() {
    let mut context = context_with_budget(0);
    with_parser(&mut context, |_, _, _, _| {
        panic!("a child must not be attempted once the task deadline is reached")
    });
    let extractor = extractor();
    assert!(
        !extractor
            .should_parse_embedded(&Metadata::new(), &context)
            .unwrap()
    );
    let record = record(&context);
    assert!(record.is_task_deadline_reached());
    for _ in 0..2 {
        extractor
            .parse_embedded(
                &mut tis(),
                &mut DefaultHandler,
                &mut Metadata::new(),
                &mut context,
                false,
            )
            .unwrap();
    }
    assert_eq!(0, record.with_exceptions(<[TikaError]>::len));
}

fn assert_limit(e: TikaError, expected: EmbeddedLimitType) {
    match e {
        TikaError::EmbeddedLimitReached { limit_type, .. } => assert_eq!(expected, limit_type),
        other => panic!("{other:?}"),
    }
}

// Java: ParsingEmbeddedDocumentExtractorTimeoutTest#testThrowOnDeadlineThrowsEmbeddedLimitReachedException
#[test]
fn test_throw_on_deadline_throws_embedded_limit_reached_exception() {
    let context = context_with_budget(0);
    record(&context).set_throw_on_deadline(true);
    let e = extractor()
        .should_parse_embedded(&Metadata::new(), &context)
        .unwrap_err();
    assert_limit(e, EmbeddedLimitType::Deadline);
}

// Java: ParsingEmbeddedDocumentExtractorTimeoutTest#testThrowOnDeadlineThrowsForEverySiblingOnceLimitHit
#[test]
fn test_throw_on_deadline_throws_for_every_sibling_once_limit_hit() {
    let context = context_with_budget(0);
    record(&context).set_throw_on_deadline(true);
    for _ in 0..2 {
        let e = extractor()
            .should_parse_embedded(&Metadata::new(), &context)
            .unwrap_err();
        assert_limit(e, EmbeddedLimitType::Deadline);
    }
}

// Java: ParsingEmbeddedDocumentExtractorTimeoutTest#testThrowOnMaxCountThrowsForEverySiblingOnceLimitHit
#[test]
fn test_throw_on_max_count_throws_for_every_sibling_once_limit_hit() {
    let mut context = ParseContext::new();
    context.set(Some(EmbeddedLimits::new(-1, false, 0, true)));
    let record = ParseRecord::new_instance(Some(&context));
    context.set(Some(record));
    context.set(Some(ParseTimeout::start(&TimeoutLimits::new(
        60_000, 60_000,
    ))));
    for _ in 0..2 {
        let e = extractor()
            .should_parse_embedded(&Metadata::new(), &context)
            .unwrap_err();
        assert_limit(e, EmbeddedLimitType::MaxCount);
    }
}

// Java: ParsingEmbeddedDocumentExtractorTimeoutTest#testThrowOnDeadlinePropagatesThroughCompositeParserUnwrapped
#[test]
fn test_throw_on_deadline_propagates_through_composite_parser_unwrapped() {
    let mut context = ParseContext::new();
    let mut limits = TimeoutLimits::new(0, 0);
    limits.set_throw_on_deadline(true);
    context.set(Some(limits));
    let container = FnParser(
        |_: &mut TikaInputStream,
         _: &mut dyn ContentHandler,
         _: &mut Metadata,
         context: &mut ParseContext| {
            extractor().should_parse_embedded(&Metadata::new(), context)?;
            Ok(())
        },
    );
    let composite = CompositeParser::with_default_registry(vec![Arc::new(container)]);
    let mut metadata = Metadata::new();
    metadata.set(&http_headers::CONTENT_TYPE, "text/plain");
    let e = composite
        .parse(&mut tis(), &mut DefaultHandler, &mut metadata, &mut context)
        .unwrap_err();
    assert_limit(e, EmbeddedLimitType::Deadline);
}

// ---- EmbeddedDepthLimitTest, adapted ----

fn nested() -> MediaType {
    MediaType::parse("application/x-nested").unwrap()
}

/// Every document contains one document of the same type, five deep.
struct NestingParser(Arc<AtomicUsize>);

impl Parser for NestingParser {
    fn get_supported_types(&self, _c: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::from([nested()])
    }
    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        _metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        self.0.fetch_add(1, Ordering::Relaxed);
        let mut s = String::new();
        tis.read_to_string(&mut s)?;
        let level: i32 = s.parse().unwrap();
        if level >= 5 {
            return Ok(());
        }
        let mut child = Metadata::new();
        child.set(&http_headers::CONTENT_TYPE, nested().to_string().as_str());
        let extractor = get_embedded_document_extractor(context);
        if extractor.should_parse_embedded(&child, context)? {
            let mut tis = TikaInputStream::from_bytes((level + 1).to_string().into_bytes());
            extractor.parse_embedded(&mut tis, handler, &mut child, context, false)?;
        }
        Ok(())
    }
}

// Java: EmbeddedDepthLimitTest#testMaxDepthCountsEmbeddingLevels — the
// documents are counted by the parser, and the flag read from the
// container's metadata (RecursiveParserWrapper is not ported yet)
#[test]
fn test_max_depth_counts_embedding_levels() {
    for (max_depth, expected_documents, limit_reached) in [
        (-1, 6, false),
        (0, 1, true),
        (1, 2, true),
        (2, 3, true),
        (3, 4, true),
        (5, 6, false),
    ] {
        let count = Arc::new(AtomicUsize::new(0));
        // two composite layers, as AutoDetectParser over DefaultParser
        let inner = CompositeParser::new(
            MediaTypeRegistry::new(),
            vec![Arc::new(NestingParser(Arc::clone(&count)))],
        );
        let parser: Arc<dyn Parser> = Arc::new(CompositeParser::new(
            MediaTypeRegistry::new(),
            vec![Arc::new(inner)],
        ));
        let mut context = ParseContext::new();
        let mut limits = EmbeddedLimits::default();
        limits.set_max_depth(max_depth);
        context.set(Some(limits));
        context.set(Some(Arc::clone(&parser)));
        let mut metadata = Metadata::new();
        metadata.set(&http_headers::CONTENT_TYPE, nested().to_string().as_str());
        parser
            .parse(
                &mut TikaInputStream::from_bytes(b"0".to_vec()),
                &mut DefaultHandler,
                &mut metadata,
                &mut context,
            )
            .unwrap();
        assert_eq!(
            expected_documents,
            count.load(Ordering::Relaxed),
            "maxDepth {max_depth}"
        );
        assert_eq!(
            limit_reached.then_some("true"),
            metadata.get(&tika_core_properties::EMBEDDED_DEPTH_LIMIT_REACHED),
            "maxDepth {max_depth}"
        );
    }
}

// ---- markup, failures, selection ----

fn xhtml_parser(context: &mut ParseContext, fail: Option<TikaError>) {
    let fail = Mutex::new(fail);
    with_parser(context, move |_, handler, metadata, _| {
        let mut xhtml = XhtmlContentHandler::new(handler, metadata);
        xhtml.start_document()?;
        xhtml.start_element_named("p")?;
        xhtml.characters_str("inner")?;
        if let Some(e) = fail.lock().unwrap().take() {
            return Err(e);
        }
        xhtml.end_element_named("p")?;
        xhtml.end_document()
    });
}

fn embed_html(context: &mut ParseContext, name: Option<&str>) -> (Result<(), TikaError>, String) {
    let mut out = ToXmlContentHandler::new();
    // inside the container's document
    out.start_prefix_mapping("", XHTML).unwrap();
    let mut metadata = Metadata::new();
    if let Some(n) = name {
        metadata.set(&tika_core_properties::RESOURCE_NAME_KEY, n);
    }
    let r = extractor().parse_embedded(&mut tis(), &mut out, &mut metadata, context, true);
    (r, out.as_string())
}

#[test]
fn output_html_wraps_the_body_in_a_package_entry() {
    let mut context = ParseContext::new();
    xhtml_parser(&mut context, None);
    let (r, xml) = embed_html(&mut context, Some("a.txt"));
    r.unwrap();
    assert_eq!(
        "<div class=\"package-entry\" xmlns=\"http://www.w3.org/1999/xhtml\"><h1>a.txt</h1><p>inner</p>
</div>",
        xml
    );

    let mut config = SaxOutputConfig::default();
    config.set_write_file_name_to_content(false);
    context.set(Some(config));
    let (r, xml) = embed_html(&mut context, Some("a.txt"));
    r.unwrap();
    assert!(!xml.contains("<h1>"), "{xml}");
}

#[test]
fn a_failed_child_is_recorded_and_its_markup_closed() {
    let mut context = ParseContext::new();
    context.set(Some(ParseRecord::new()));
    xhtml_parser(
        &mut context,
        Some(TikaError::encrypted_document_msg("locked")),
    );
    let (r, xml) = embed_html(&mut context, None);
    r.unwrap();
    assert!(xml.ends_with("<p>inner</p></div>"), "{xml}");
    assert_eq!(
        vec!["locked".to_string()],
        record(&context).with_exceptions(|es| es.iter().map(|e| e.to_string()).collect::<Vec<_>>())
    );
}

#[test]
fn a_corrupt_child_stops_the_container_as_an_io_error() {
    let mut context = ParseContext::new();
    xhtml_parser(&mut context, Some(TikaError::corrupted_file("bad")));
    let (r, xml) = embed_html(&mut context, None);
    let e = r.unwrap_err();
    assert!(matches!(e, TikaError::Io(_)), "{e:?}");
    assert_eq!(
        "org.apache.tika.exception.CorruptedFileException: bad",
        e.to_string()
    );
    // the entry is still closed
    assert!(xml.ends_with("</div>"), "{xml}");
}

#[test]
fn non_tika_failures_propagate() {
    let mut context = ParseContext::new();
    xhtml_parser(&mut context, Some(TikaError::sax("handler broke")));
    let (r, _) = embed_html(&mut context, None);
    assert_eq!("handler broke", r.unwrap_err().to_string());
}

#[test]
fn count_and_close_shield_bookkeeping() {
    let mut context = ParseContext::new();
    let record = ParseRecord::new();
    context.set(Some(record.clone()));
    with_parser(&mut context, |tis, _, _, context| {
        assert!(tis.is_close_shield());
        assert_eq!(
            1,
            context.get::<ParseRecord>().unwrap().get_embedded_depth()
        );
        Ok(())
    });
    let mut t = tis();
    extractor()
        .parse_embedded(
            &mut t,
            &mut DefaultHandler,
            &mut Metadata::new(),
            &mut context,
            false,
        )
        .unwrap();
    assert!(!t.is_close_shield());
    assert_eq!(0, record.get_embedded_depth());
    assert_eq!(1, record.get_embedded_count());
}

struct NamedOnly;

impl DocumentSelector for NamedOnly {
    fn select(&self, metadata: &Metadata) -> bool {
        metadata
            .get(&tika_core_properties::RESOURCE_NAME_KEY)
            .is_some()
    }
}

struct TxtOnly;

impl FilenameFilter for TxtOnly {
    fn accept(&self, dir: &Path, name: &str) -> bool {
        assert_eq!(Path::new(""), dir);
        name.ends_with(".txt")
    }
}

#[test]
fn selector_then_filename_filter() {
    let named = |n: &str| {
        let mut m = Metadata::new();
        m.set(&tika_core_properties::RESOURCE_NAME_KEY, n);
        m
    };
    let mut context = ParseContext::new();
    context.set::<Arc<dyn FilenameFilter>>(Some(Arc::new(TxtOnly)));
    let e = extractor();
    assert!(e.should_parse_embedded(&named("a.txt"), &context).unwrap());
    assert!(!e.should_parse_embedded(&named("a.pdf"), &context).unwrap());
    // no name: the filter is not asked
    assert!(e.should_parse_embedded(&Metadata::new(), &context).unwrap());
    // a selector decides alone
    context.set::<Arc<dyn DocumentSelector>>(Some(Arc::new(NamedOnly)));
    assert!(e.should_parse_embedded(&named("a.pdf"), &context).unwrap());
    assert!(!e.should_parse_embedded(&Metadata::new(), &context).unwrap());
}

#[test]
fn leaf_parser_is_found_through_decorators_and_composites() {
    struct Leaf;
    impl Parser for Leaf {
        fn get_supported_types(&self, _c: &ParseContext) -> BTreeSet<MediaType> {
            BTreeSet::from([TEXT_PLAIN.clone()])
        }
        fn parse(
            &self,
            tis: &mut TikaInputStream,
            handler: &mut dyn ContentHandler,
            metadata: &mut Metadata,
            context: &mut ParseContext,
        ) -> Result<(), TikaError> {
            EmptyParser.parse(tis, handler, metadata, context)
        }
        fn class_name(&self) -> &'static str {
            "test.Leaf"
        }
    }
    let leaf: Arc<dyn Parser> = Arc::new(Leaf);
    let decorated = ParserDecorator::with_types(Arc::clone(&leaf), BTreeSet::new());
    let inner = CompositeParser::new(
        MediaTypeRegistry::new(),
        vec![Arc::new(EmptyParser), decorated],
    );
    let outer: Arc<dyn Parser> = Arc::new(CompositeParser::new(
        MediaTypeRegistry::new(),
        vec![Arc::new(inner)],
    ));
    let mut context = ParseContext::new();
    assert!(try_to_find_existing_leaf_parser("test.Leaf", &context).is_none());
    context.set(Some(Arc::clone(&outer)));
    let found = try_to_find_existing_leaf_parser("test.Leaf", &context).unwrap();
    assert!(Arc::ptr_eq(&leaf, &found));
    assert!(try_to_find_existing_leaf_parser("test.Missing", &context).is_none());
    assert!(Arc::ptr_eq(
        &outer,
        &try_to_find_existing_leaf_parser("org.apache.tika.parser.CompositeParser", &context)
            .unwrap()
    ));
}
