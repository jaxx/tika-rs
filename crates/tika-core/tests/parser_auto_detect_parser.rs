// SPDX-License-Identifier: Apache-2.0

//! Ports of `TempLimitFailsTheTaskTest` and the `DefaultParser` tests of
//! `CompositeParserTest`, plus `AutoDetectParser`'s own rules: detection
//! into `Content-Type`, the zero-byte check, `MetadataOnlyParse`, the
//! zip-bomb guard, the embedded parser/detector seeding, handler
//! decoration and digesting.

use std::collections::BTreeSet;
use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use tika_core::config::TempLimits;
use tika_core::detect::{CompositeDetector, Detector};
use tika_core::digest::{Digester, DigesterFactory, SkipContainerDocumentDigest};
use tika_core::error::TikaError;
use tika_core::extractor::embedded_document_util::get_embedded_document_extractor;
use tika_core::io::{TempBytesBudget, TikaInputStream};
use tika_core::java::io::{ByteArrayInputStream, InputStream};
use tika_core::metadata::{Metadata, http_headers, tika_core_properties};
use tika_core::mime::{MediaType, MediaTypeRegistry, OCTET_STREAM};
use tika_core::parser::{
    AutoDetectParser, AutoDetectParserConfig, CompositeParser, DefaultParser, EmptyParser,
    MetadataOnlyParse, ParseContext, ParseRecord, Parser, ParsingIntent, RecursiveParserWrapper,
};
use tika_core::sax::{
    BasicContentHandlerFactory, ContentHandler, ContentHandlerDecoratorFactory, DefaultHandler,
    HandlerType, RecursiveParserWrapperHandler, SaxResult, ToXmlContentHandler,
    XhtmlContentHandler,
};

const MB: usize = 1024 * 1024;

fn spools() -> MediaType {
    MediaType::parse("application/x-tika-test-spools").unwrap()
}

#[derive(Debug, Clone, Copy)]
enum OnLimit {
    Throw,
    Swallow,
    WrapTika,
    WrapSax,
}

/// Spools its input, as a parser that needs random access does.
struct SpoolingParser {
    on_limit: OnLimit,
    parsed: AtomicUsize,
}

impl SpoolingParser {
    fn new(on_limit: OnLimit) -> Self {
        SpoolingParser {
            on_limit,
            parsed: AtomicUsize::new(0),
        }
    }
}

impl Parser for SpoolingParser {
    fn get_supported_types(&self, _c: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::from([spools()])
    }
    fn parse(
        &self,
        tis: &mut TikaInputStream,
        _handler: &mut dyn ContentHandler,
        _metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        self.parsed.fetch_add(1, Ordering::Relaxed);
        if let Err(e) = tis.get_path() {
            let e = TikaError::from(e);
            return match self.on_limit {
                OnLimit::Swallow => Ok(()),
                OnLimit::WrapTika => Err(TikaError::tika("wrapped").with_source(e)),
                OnLimit::WrapSax => Err(TikaError::sax("wrapped").with_source(e)),
                OnLimit::Throw => Err(e),
            };
        }
        Ok(())
    }
}

fn context_with_budget() -> ParseContext {
    let mut context = ParseContext::new();
    context.set_arc(Some(Arc::new(TempBytesBudget::new(MB as i64))));
    context
}

fn three_mb() -> TikaInputStream {
    TikaInputStream::from_stream(ByteArrayInputStream::new(vec![0u8; 3 * MB]), None, None)
}

fn parse(
    parser: &dyn Parser,
    type_: &MediaType,
    context: &mut ParseContext,
) -> Result<(), TikaError> {
    let mut metadata = Metadata::new();
    metadata.set(
        &tika_core_properties::CONTENT_TYPE_USER_OVERRIDE,
        type_.to_string().as_str(),
    );
    parser.parse(&mut three_mb(), &mut DefaultHandler, &mut metadata, context)
}

// Java: TempLimitFailsTheTaskTest#testLimitReachesTheCallerAsItself
#[test]
fn test_limit_reaches_the_caller_as_itself() {
    for on_limit in [
        OnLimit::Throw,
        OnLimit::Swallow,
        OnLimit::WrapTika,
        OnLimit::WrapSax,
    ] {
        let parser = AutoDetectParser::with_parsers(vec![Arc::new(SpoolingParser::new(on_limit))]);
        let e = parse(&parser, &spools(), &mut context_with_budget()).unwrap_err();
        assert!(
            matches!(e, TikaError::TempLimitReached { .. }),
            "{on_limit:?}: {e:?}"
        );
    }
}

// Java: TempLimitFailsTheTaskTest#testTempLimitsInTheContextLimitsTheParse
#[test]
fn test_temp_limits_in_the_context_limits_the_parse() {
    let parser =
        AutoDetectParser::with_parsers(vec![Arc::new(SpoolingParser::new(OnLimit::Throw))]);
    let mut context = ParseContext::new();
    context.set(Some(TempLimits::new(MB as i64)));
    let e = parse(&parser, &spools(), &mut context).unwrap_err();
    assert!(matches!(e, TikaError::TempLimitReached { .. }), "{e:?}");
}

// Java: TempLimitFailsTheTaskTest#testNoTempLimitsNoLimit
#[test]
fn test_no_temp_limits_no_limit() {
    let parser =
        AutoDetectParser::with_parsers(vec![Arc::new(SpoolingParser::new(OnLimit::Throw))]);
    parse(&parser, &spools(), &mut ParseContext::new()).unwrap();
}

fn container() -> MediaType {
    MediaType::parse("application/x-tika-test-container").unwrap()
}

/// Two embedded streams; the first is over the budget, and a failed entry
/// is skipped.
struct ContainerParser;

impl Parser for ContainerParser {
    fn get_supported_types(&self, _c: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::from([container()])
    }
    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        _metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        for size in [3 * MB, 1024] {
            let mut entry = TikaInputStream::from_stream(
                ByteArrayInputStream::new(vec![0u8; size]),
                None,
                None,
            );
            let extractor = get_embedded_document_extractor(context);
            // next entry
            let _ =
                extractor.parse_embedded(&mut entry, handler, &mut Metadata::new(), context, false);
        }
        Ok(())
    }
}

// Java: TempLimitFailsTheTaskTest#testEmbeddedLimitEndsTheContainer
#[test]
fn test_embedded_limit_ends_the_container() {
    let embedded = Arc::new(SpoolingParser::new(OnLimit::Throw));
    let mut context = context_with_budget();
    // not an AutoDetectParser: only the extractor can put the entry under the budget
    context.set::<Arc<dyn Parser>>(Some(Arc::clone(&embedded) as Arc<dyn Parser>));
    let parser = AutoDetectParser::with_parsers(vec![Arc::new(ContainerParser)]);
    let e = parse(&parser, &container(), &mut context).unwrap_err();
    assert!(matches!(e, TikaError::TempLimitReached { .. }), "{e:?}");
    assert_eq!(
        1,
        embedded.parsed.load(Ordering::Relaxed),
        "the entry after the limit was parsed"
    );
}

/// Spools the stream during detection.
#[derive(Debug)]
struct SpoolingDetector;

impl Detector for SpoolingDetector {
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        _metadata: &mut Metadata,
        _context: &ParseContext,
    ) -> io::Result<MediaType> {
        tis.unwrap().get_path()?;
        Ok(OCTET_STREAM.clone())
    }
}

// Java: TempLimitFailsTheTaskTest#testDetectionIsBudgeted
#[test]
fn test_detection_is_budgeted() {
    let mut tis = three_mb();
    let context = context_with_budget();
    TempLimits::apply(Some(&tis), Some(&context)).unwrap();
    let e = CompositeDetector::new(vec![Arc::new(SpoolingDetector)])
        .detect(Some(&mut tis), &mut Metadata::new(), &context)
        .unwrap_err();
    assert!(matches!(
        TikaError::from(e),
        TikaError::TempLimitReached { .. }
    ));
}

/// `testDefaultParserNeverDispatchesToSpiEnricher`'s engine: an enricher
/// the service loader found.
struct SpiEngine;

impl Parser for SpiEngine {
    fn get_supported_types(&self, _c: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::from([
            MediaType::image("png").unwrap(),
            MediaType::image("jp2").unwrap(),
        ])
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
    fn is_content_enricher(&self) -> bool {
        true
    }
}

struct PngParser;

impl Parser for PngParser {
    fn get_supported_types(&self, _c: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::from([MediaType::image("png").unwrap()])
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
}

// Java: CompositeParserTest#testDefaultParserNeverDispatchesToSpiEnricher
#[test]
fn test_default_parser_never_dispatches_to_spi_enricher() {
    let png = MediaType::image("png").unwrap();
    let defaults = Arc::new(DefaultParser::with_parsers(
        None,
        vec![Arc::new(SpiEngine)],
        &[],
    ));
    let context = ParseContext::new();
    assert!(
        defaults
            .get_all_component_parsers()
            .iter()
            .any(|p| p.is_content_enricher()),
        "the SPI loaded the engine"
    );
    assert!(!defaults.get_parsers(&context).contains_key(&png));
    assert!(
        !defaults
            .get_parsers(&context)
            .contains_key(&MediaType::image("jp2").unwrap())
    );

    // the documented "customize one parser" shape
    let image_parser: Arc<dyn Parser> = Arc::new(PngParser);
    let composite =
        CompositeParser::with_default_registry(vec![Arc::clone(&image_parser), defaults]);
    assert!(Arc::ptr_eq(
        &image_parser,
        &composite.get_parsers(&context)[&png]
    ));
}

// Java: CompositeParserTest#testDefaultParser (the registry is a snapshot:
// equal content, not the same object)
#[test]
fn test_default_parser() {
    let parser = DefaultParser::new();
    let default = MediaTypeRegistry::get_default_registry();
    assert_eq!(default.types(), parser.get_media_type_registry().types());
    let bmp = MediaType::image("x-ms-bmp").unwrap();
    assert_eq!(
        default.normalize(&bmp),
        parser.get_media_type_registry().normalize(&bmp)
    );
}

#[test]
fn default_parser_orders_tika_parsers_first_so_others_win() {
    struct Named(&'static str);
    impl Parser for Named {
        fn get_supported_types(&self, _c: &ParseContext) -> BTreeSet<MediaType> {
            BTreeSet::from([MediaType::parse("text/plain").unwrap()])
        }
        fn parse(
            &self,
            _tis: &mut TikaInputStream,
            _handler: &mut dyn ContentHandler,
            _metadata: &mut Metadata,
            _context: &mut ParseContext,
        ) -> Result<(), TikaError> {
            Ok(())
        }
        fn class_name(&self) -> &'static str {
            self.0
        }
    }
    let p = DefaultParser::with_parsers(
        None,
        vec![
            Arc::new(Named("com.example.Custom")),
            Arc::new(Named("org.apache.tika.parser.txt.TXTParser")),
            Arc::new(Named("org.apache.tika.parser.Excluded")),
        ],
        &["org.apache.tika.parser.Excluded"],
    );
    let names: Vec<_> = p
        .get_all_component_parsers()
        .iter()
        .map(|p| p.class_name())
        .collect();
    assert_eq!(
        vec!["org.apache.tika.parser.txt.TXTParser", "com.example.Custom"],
        names
    );
    assert_eq!(
        "com.example.Custom",
        p.get_parsers(&ParseContext::new())[&MediaType::parse("text/plain").unwrap()].class_name()
    );
    assert_eq!(
        vec!["org.apache.tika.parser.Excluded"],
        p.get_excluded_classes()
    );
}

// ---- AutoDetectParser's own rules ----

/// Records what it saw in the context, and writes a paragraph.
#[derive(Default)]
struct Recording {
    seen: Mutex<Vec<String>>,
}

impl Parser for Recording {
    fn get_supported_types(&self, _c: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::from([MediaType::parse("text/plain").unwrap()])
    }
    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let mut seen = self.seen.lock().unwrap();
        seen.push(format!(
            "intent={:?} parser={} detector={}",
            context.get::<ParsingIntent>(),
            context
                .get::<Arc<dyn Parser>>()
                .map(|p| p.class_name())
                .unwrap_or("-"),
            context.get::<Arc<dyn Detector>>().is_some()
        ));
        let mut xhtml = XhtmlContentHandler::new(handler, metadata);
        xhtml.start_document()?;
        xhtml.element("p", "hello")?;
        xhtml.end_document()
    }
}

fn text(bytes: &[u8]) -> (TikaInputStream, Metadata) {
    let mut m = Metadata::new();
    m.set(&tika_core_properties::RESOURCE_NAME_KEY, "a.txt");
    (TikaInputStream::from_bytes(bytes.to_vec()), m)
}

#[test]
fn detects_then_dispatches_and_seeds_the_context() {
    let recording = Arc::new(Recording::default());
    let parser = AutoDetectParser::with_parsers(vec![Arc::clone(&recording) as Arc<dyn Parser>]);
    let (mut tis, mut metadata) = text(b"hello world");
    let mut out = ToXmlContentHandler::new();
    let mut context = ParseContext::new();
    parser
        .parse(&mut tis, &mut out, &mut metadata, &mut context)
        .unwrap();
    assert_eq!(
        Some("text/plain"),
        metadata.get(&http_headers::CONTENT_TYPE)
    );
    assert!(out.as_string().contains("<p>hello</p>"));
    assert_eq!(
        vec!["intent=Some(WillParse) parser=org.apache.tika.parser.AutoDetectParser detector=true"],
        *recording.seen.lock().unwrap()
    );
    // a caller's own embedded parser is kept
    let mut context = ParseContext::new();
    context.set::<Arc<dyn Parser>>(Some(Arc::new(EmptyParser)));
    let (mut tis, mut metadata) = text(b"hello world");
    parser
        .parse(&mut tis, &mut DefaultHandler, &mut metadata, &mut context)
        .unwrap();
    assert!(
        recording.seen.lock().unwrap()[1].contains("parser=org.apache.tika.parser.EmptyParser")
    );
}

#[test]
fn zero_bytes_fail_unless_configured() {
    let parser = AutoDetectParser::with_parsers(vec![Arc::new(Recording::default())]);
    let (mut tis, mut metadata) = text(b"");
    let e = parser
        .parse(
            &mut tis,
            &mut DefaultHandler,
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap_err();
    assert!(matches!(e, TikaError::ZeroByteFile { .. }));
    assert_eq!("InputStream must have > 0 bytes", e.to_string());

    let mut parser = parser;
    let mut config = AutoDetectParserConfig::new();
    config.set_throw_on_zero_bytes(false);
    parser.set_auto_detect_parser_config(config);
    let (mut tis, mut metadata) = text(b"");
    parser
        .parse(
            &mut tis,
            &mut DefaultHandler,
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap();
}

#[test]
fn metadata_only_parse_detects_and_stops() {
    let recording = Arc::new(Recording::default());
    let parser = AutoDetectParser::with_parsers(vec![Arc::clone(&recording) as Arc<dyn Parser>]);
    let mut context = ParseContext::new();
    context.set(Some(MetadataOnlyParse::INSTANCE));
    // even an empty stream: the zero-byte check comes after
    let (mut tis, mut metadata) = text(b"");
    parser
        .parse(&mut tis, &mut DefaultHandler, &mut metadata, &mut context)
        .unwrap();
    assert_eq!(
        Some("text/plain"),
        metadata.get(&http_headers::CONTENT_TYPE)
    );
    assert!(recording.seen.lock().unwrap().is_empty());
}

/// Nests elements until stopped.
struct Bomb;

impl Parser for Bomb {
    fn get_supported_types(&self, _c: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::from([MediaType::parse("text/plain").unwrap()])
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
        loop {
            xhtml.start_element_named("div")?;
        }
    }
}

#[test]
fn nesting_bomb_is_a_zip_bomb() {
    let parser = AutoDetectParser::with_parsers(vec![Arc::new(Bomb)]);
    let (mut tis, mut metadata) = text(b"x");
    let e = parser
        .parse(
            &mut tis,
            &mut DefaultHandler,
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap_err();
    assert!(matches!(e, TikaError::Tika { .. }), "{e:?}");
    assert_eq!("Zip bomb detected!", e.to_string());
    let cause = std::error::Error::source(&e).unwrap();
    assert_eq!(
        "Suspected zip bomb: 100 levels of XML element nesting",
        cause.to_string()
    );
}

/// Counts the characters it lets through.
#[derive(Debug, Default)]
struct Counting(Arc<AtomicUsize>);

impl ContentHandlerDecoratorFactory for Counting {
    fn decorate<'a>(
        &self,
        handler: Box<dyn ContentHandler + 'a>,
        _metadata: &Metadata,
        _context: &ParseContext,
    ) -> Box<dyn ContentHandler + 'a> {
        struct Wrap<'a>(Box<dyn ContentHandler + 'a>, Arc<AtomicUsize>);
        impl ContentHandler for Wrap<'_> {
            fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
                Some(&mut *self.0)
            }
            fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
                Some(&*self.0)
            }
            fn characters(&mut self, ch: &str) -> SaxResult {
                self.1.fetch_add(ch.len(), Ordering::Relaxed);
                self.0.characters(ch)
            }
        }
        Box::new(Wrap(handler, Arc::clone(&self.0)))
    }
}

#[test]
fn only_the_top_level_handler_is_decorated() {
    let count = Arc::new(AtomicUsize::new(0));
    let mut config = AutoDetectParserConfig::new();
    config.set_content_handler_decorator_factory(Arc::new(Counting(Arc::clone(&count))));
    let mut parser = AutoDetectParser::with_parsers(vec![Arc::new(Recording::default())]);
    parser.set_auto_detect_parser_config(config);

    let (mut tis, mut metadata) = text(b"hello");
    parser
        .parse(
            &mut tis,
            &mut DefaultHandler,
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap();
    let top = count.load(Ordering::Relaxed);
    assert!(top >= "hello".len());

    // inside a parse (depth > 0), not decorated
    let mut context = ParseContext::new();
    let record = ParseRecord::new();
    let outer = Metadata::new();
    record.before_parse(&outer);
    context.set(Some(record));
    let (mut tis, mut metadata) = text(b"hello");
    parser
        .parse(&mut tis, &mut DefaultHandler, &mut metadata, &mut context)
        .unwrap();
    assert_eq!(top, count.load(Ordering::Relaxed));
}

/// Writes the stream's length as the "digest".
#[derive(Debug)]
struct LengthDigesterFactory {
    skip_container: bool,
}

struct LengthDigester;

impl Digester for LengthDigester {
    fn digest(
        &self,
        tis: &mut TikaInputStream,
        metadata: &mut Metadata,
        _context: &ParseContext,
    ) -> io::Result<()> {
        let mut all = Vec::new();
        tis.mark(usize::MAX);
        let mut b = [0u8; 64];
        loop {
            let n = io::Read::read(tis, &mut b)?;
            if n == 0 {
                break;
            }
            all.extend_from_slice(&b[..n]);
        }
        tis.reset()?;
        metadata.set_str("X-Test-Digest", all.len().to_string().as_str());
        Ok(())
    }
}

impl DigesterFactory for LengthDigesterFactory {
    fn build(&self) -> Box<dyn Digester> {
        Box::new(LengthDigester)
    }
    fn is_skip_container_document_digest(&self) -> bool {
        self.skip_container
    }
}

#[test]
fn digests_before_detection_when_configured() {
    let parser = AutoDetectParser::with_parsers(vec![Arc::new(Recording::default())]);
    let digest = |factory: Option<LengthDigesterFactory>, skip_marker: bool, depth: Option<i32>| {
        let mut context = ParseContext::new();
        if let Some(f) = factory {
            context.set::<Arc<dyn DigesterFactory>>(Some(Arc::new(f)));
        }
        if skip_marker {
            context.set(Some(SkipContainerDocumentDigest::INSTANCE));
        }
        let (mut tis, mut metadata) = text(b"hello");
        if let Some(d) = depth {
            metadata.set_int(&tika_core_properties::EMBEDDED_DEPTH, d);
        }
        parser
            .parse(&mut tis, &mut DefaultHandler, &mut metadata, &mut context)
            .unwrap();
        metadata.get("X-Test-Digest").map(str::to_string)
    };
    let f = |skip_container| Some(LengthDigesterFactory { skip_container });
    assert_eq!(None, digest(None, false, None));
    assert_eq!(Some("5".to_string()), digest(f(false), false, None));
    assert_eq!(None, digest(f(true), false, None));
    assert_eq!(None, digest(f(false), true, Some(0)));
    assert_eq!(Some("5".to_string()), digest(f(true), false, Some(1)));
}

#[test]
fn parse_default_uses_a_fresh_context() {
    let parser = AutoDetectParser::with_parsers(vec![Arc::new(Recording::default())]);
    let (mut tis, mut metadata) = text(b"hi");
    parser
        .parse_default(&mut tis, &mut DefaultHandler, &mut metadata)
        .unwrap();
    assert!(metadata.get(&http_headers::CONTENT_TYPE).is_some());
}

/// Records the characters it lets through.
#[derive(Debug, Default)]
struct RecordingDecorator(Arc<Mutex<String>>);

impl ContentHandlerDecoratorFactory for RecordingDecorator {
    fn decorate<'a>(
        &self,
        handler: Box<dyn ContentHandler + 'a>,
        _metadata: &Metadata,
        _context: &ParseContext,
    ) -> Box<dyn ContentHandler + 'a> {
        struct Wrap<'a>(Box<dyn ContentHandler + 'a>, Arc<Mutex<String>>);
        impl ContentHandler for Wrap<'_> {
            fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
                Some(&mut *self.0)
            }
            fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
                Some(&*self.0)
            }
            fn characters(&mut self, ch: &str) -> SaxResult {
                self.1.lock().unwrap().push_str(ch);
                self.0.characters(ch)
            }
        }
        Box::new(Wrap(handler, Arc::clone(&self.0)))
    }
}

/// Detection by the declared type.
#[derive(Debug)]
struct DeclaredType;

impl Detector for DeclaredType {
    fn detect(
        &self,
        _tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        _context: &ParseContext,
    ) -> io::Result<MediaType> {
        Ok(metadata
            .get(&http_headers::CONTENT_TYPE)
            .and_then(MediaType::parse)
            .unwrap_or_else(|| MediaType::parse("text/plain").unwrap()))
    }
}

/// Writes "top", then a text child that writes "child".
struct OneChildContainer;

impl Parser for OneChildContainer {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::from([
            MediaType::application("x-one-child").unwrap(),
            MediaType::parse("text/plain").unwrap(),
        ])
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let mut text = String::new();
        io::Read::read_to_string(tis, &mut text)?;
        let is_container =
            metadata.get(&http_headers::CONTENT_TYPE) == Some("application/x-one-child");
        let mut xhtml = XhtmlContentHandler::new(handler, metadata);
        xhtml.start_document()?;
        xhtml.characters(&text)?;
        if is_container {
            let mut child = TikaInputStream::from_bytes("child");
            get_embedded_document_extractor(context).parse_embedded(
                &mut child,
                &mut xhtml,
                &mut Metadata::new(),
                context,
                false,
            )?;
        }
        xhtml.end_document()?;
        Ok(())
    }
}

// Java: AutoDetectParser#decorateHandler's RecursiveParserWrapper branch
#[test]
fn under_the_recursive_parser_wrapper_every_handler_is_decorated() {
    let seen = Arc::new(Mutex::new(String::new()));
    let mut config = AutoDetectParserConfig::new();
    config.set_content_handler_decorator_factory(Arc::new(RecordingDecorator(Arc::clone(&seen))));
    let mut parser = AutoDetectParser::with_detector_and_parsers(
        Arc::new(DeclaredType),
        vec![Arc::new(OneChildContainer)],
    );
    parser.set_auto_detect_parser_config(config);

    let mut metadata = Metadata::new();
    metadata.set(&http_headers::CONTENT_TYPE, "application/x-one-child");
    let mut handler = RecursiveParserWrapperHandler::new(Arc::new(
        BasicContentHandlerFactory::new(HandlerType::Text, -1),
    ));
    RecursiveParserWrapper::new(Arc::new(parser))
        .parse(
            &mut TikaInputStream::from_bytes("top"),
            &mut handler,
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap();
    let seen = seen.lock().unwrap();
    assert!(seen.contains("top"), "{seen:?}");
    // the child's handler is the wrapper's own, decorated too
    assert!(seen.contains("child"), "{seen:?}");
}
