// SPDX-License-Identifier: Apache-2.0

//! Ports of `CompositeParserTest`, `ParserDecoratorTest` and
//! `ParseRecordExternalReferenceTest`, plus the dispatch and
//! failure-mapping rules of `CompositeParser.parse`.

use std::collections::{BTreeSet, HashMap};
use std::io::{self, Read};
use std::sync::Arc;

use tika_core::config::{EmbeddedLimits, ParseTimeout, TimeoutLimits};
use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::java::io::InputStream;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties};
use tika_core::mime::{MediaType, MediaTypeRegistry, OCTET_STREAM, TEXT_PLAIN};
use tika_core::parser::{
    CompositeParser, EmptyParser, ParseContext, ParseRecord, Parser, ParserDecorator,
};
use tika_core::sax::{
    BodyContentHandler, ContentHandler, SaxResult, ToXmlContentHandler, WriteOutContentHandler,
    XhtmlContentHandler,
};

fn registry() -> MediaTypeRegistry {
    MediaTypeRegistry::get_default_registry().clone()
}

fn types(ts: &[&MediaType]) -> BTreeSet<MediaType> {
    ts.iter().map(|t| (*t).clone()).collect()
}

/// An `EmptyParser` subclass overriding `getSupportedTypes` (Java's
/// anonymous classes in these tests).
struct Typed {
    types: BTreeSet<MediaType>,
    enricher: bool,
}

impl Typed {
    fn arc(ts: &[&MediaType]) -> Arc<dyn Parser> {
        Arc::new(Typed {
            types: types(ts),
            enricher: false,
        })
    }
}

impl Parser for Typed {
    fn get_supported_types(&self, _c: &ParseContext) -> BTreeSet<MediaType> {
        self.types.clone()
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
        self.enricher
    }
}

/// `DummyParser`: adds fixed metadata, writes optional text.
struct DummyParser {
    types: BTreeSet<MediaType>,
    metadata: Vec<(&'static str, &'static str)>,
    xml_text: Option<&'static str>,
}

impl Parser for DummyParser {
    fn get_supported_types(&self, _c: &ParseContext) -> BTreeSet<MediaType> {
        self.types.clone()
    }
    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        for (k, v) in &self.metadata {
            metadata.add_str(k, *v);
        }
        let mut xhtml = XhtmlContentHandler::new(handler, metadata);
        xhtml.start_document()?;
        if let Some(t) = self.xml_text {
            xhtml.characters(t)?;
        }
        xhtml.end_document()
    }
    fn class_name(&self) -> &'static str {
        "test.DummyParser"
    }
}

// Java: CompositeParserTest#testFindDuplicateParsers
#[test]
fn test_find_duplicate_parsers() {
    let a = Typed::arc(&[&TEXT_PLAIN]);
    let b = Typed::arc(&[&TEXT_PLAIN]);
    let c = Typed::arc(&[&OCTET_STREAM]);
    let composite = CompositeParser::new(
        registry(),
        vec![Arc::clone(&a), Arc::clone(&b), Arc::clone(&c)],
    );
    let duplicates = composite.find_duplicate_parsers(&ParseContext::new());
    assert_eq!(1, duplicates.len());
    let parsers = &duplicates[&*TEXT_PLAIN];
    assert_eq!(2, parsers.len());
    assert!(Arc::ptr_eq(&a, &parsers[0]));
    assert!(Arc::ptr_eq(&b, &parsers[1]));
}

// Java: CompositeParserTest#testEnricherFillsGapsOnly
#[test]
fn test_enricher_fills_gaps_only() {
    let png = MediaType::image("png").unwrap();
    let jp2 = MediaType::image("jp2").unwrap();
    let image_parser = Typed::arc(&[&png]);
    let engine: Arc<dyn Parser> = Arc::new(Typed {
        types: types(&[&png, &jp2]),
        enricher: true,
    });
    for parsers in [
        vec![Arc::clone(&image_parser), Arc::clone(&engine)],
        vec![Arc::clone(&engine), Arc::clone(&image_parser)],
    ] {
        let map = CompositeParser::new(registry(), parsers).get_parsers(&ParseContext::new());
        assert!(Arc::ptr_eq(&image_parser, &map[&png]));
        assert!(Arc::ptr_eq(&engine, &map[&jp2]));
    }
    let composite = CompositeParser::new(
        registry(),
        vec![
            Arc::clone(&image_parser),
            ParserDecorator::with_types(Arc::clone(&engine), types(&[&png, &jp2])),
        ],
    );
    assert!(Arc::ptr_eq(
        &image_parser,
        &composite.get_parsers(&ParseContext::new())[&png]
    ));
}

// Java: CompositeParserTest#testDefaultParserNeverDispatchesToSpiEnricher and
// #testDefaultParser wait for DefaultParser.

fn parse_with(composite: &CompositeParser, content_type: &MediaType) -> Metadata {
    let mut metadata = Metadata::new();
    metadata.add(&http_headers::CONTENT_TYPE, &content_type.to_string());
    let mut handler = BodyContentHandler::default();
    composite
        .parse(
            &mut TikaInputStream::from_bytes(Vec::new()),
            &mut handler,
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap();
    metadata
}

// Java: CompositeParserTest#testMimeTypeAliases
#[test]
fn test_mime_type_aliases() {
    let bmp_canonical = MediaType::image("bmp").unwrap();
    let bmp_canonical_parser: Arc<dyn Parser> = Arc::new(DummyParser {
        types: types(&[&bmp_canonical]),
        metadata: vec![("BMP", "True"), ("Canonical", "True")],
        xml_text: None,
    });
    let bmp_alias = MediaType::image("x-ms-bmp").unwrap();
    let bmp_alias_parser: Arc<dyn Parser> = Arc::new(DummyParser {
        types: types(&[&bmp_alias]),
        metadata: vec![("BMP", "True"), ("Alias", "True")],
        xml_text: None,
    });
    let canonical = CompositeParser::new(registry(), vec![Arc::clone(&bmp_canonical_parser)]);
    let alias = CompositeParser::new(registry(), vec![Arc::clone(&bmp_alias_parser)]);
    let both = CompositeParser::new(registry(), vec![bmp_canonical_parser, bmp_alias_parser]);

    let m = parse_with(&canonical, &bmp_canonical);
    assert_eq!(Some("True"), m.get("BMP"));
    assert_eq!(Some("True"), m.get("Canonical"));

    let m = parse_with(&alias, &bmp_alias);
    assert_eq!(Some("True"), m.get("BMP"));
    assert_eq!(Some("True"), m.get("Alias"));

    let m = parse_with(&canonical, &bmp_alias);
    assert_eq!(Some("True"), m.get("BMP"));
    assert_eq!(Some("True"), m.get("Canonical"));

    let m = parse_with(&alias, &bmp_canonical);
    assert_eq!(Some("True"), m.get("BMP"));
    assert_eq!(Some("True"), m.get("Alias"));

    // when both are there, the last one registered (the alias one) wins
    let m = parse_with(&both, &bmp_canonical);
    assert_eq!(Some("True"), m.get("BMP"));
    assert_eq!(Some("True"), m.get("Alias"));
}

/// Checkpoints the context's clock.
struct Checkpointing;

impl Parser for Checkpointing {
    fn get_supported_types(&self, _c: &ParseContext) -> BTreeSet<MediaType> {
        types(&[&TEXT_PLAIN])
    }
    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        _handler: &mut dyn ContentHandler,
        _metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        ParseTimeout::checkpoint_context(Some(context));
        Ok(())
    }
}

// Java: CompositeParserTest#testPreInstalledRecordAndTimeoutSurviveFirstParse
#[test]
fn test_pre_installed_record_and_timeout_survive_first_parse() {
    let composite = CompositeParser::new(registry(), vec![Arc::new(Checkpointing)]);
    let mut context = ParseContext::new();
    context.set(Some(TimeoutLimits::new(100_000, 100_000)));
    // the caller pre-installs, as PipesServer/ParseHandler do
    let watchdog_held = ParseTimeout::get_or_create(Some(&mut context));
    context.set(Some(ParseRecord::new_instance(Some(&context))));
    let pre_installed_record = context.get::<ParseRecord>().unwrap().clone();

    let silent_before = watchdog_held.millis_since_last_progress();
    std::thread::sleep(std::time::Duration::from_millis(20));

    let mut metadata = Metadata::new();
    metadata.add(&http_headers::CONTENT_TYPE, &TEXT_PLAIN.to_string());
    composite
        .parse(
            &mut TikaInputStream::from_bytes(Vec::new()),
            &mut BodyContentHandler::default(),
            &mut metadata,
            &mut context,
        )
        .unwrap();

    assert!(Arc::ptr_eq(
        &watchdog_held,
        &context.get_arc::<ParseTimeout>().unwrap()
    ));
    assert!(pre_installed_record.same(context.get::<ParseRecord>().unwrap()));
    assert!(watchdog_held.millis_since_last_progress() < silent_before + 20);
}

// Java: ParserDecoratorTest#withAndWithoutTypes
#[test]
fn with_and_without_types() {
    let only_txt = types(&[&TEXT_PLAIN]);
    let only_oct = types(&[&OCTET_STREAM]);
    let both = types(&[&TEXT_PLAIN, &OCTET_STREAM]);
    let context = ParseContext::new();
    let dummy = |ts: &BTreeSet<MediaType>| -> Arc<dyn Parser> {
        Arc::new(DummyParser {
            types: ts.clone(),
            metadata: Vec::new(),
            xml_text: Some(""),
        })
    };

    // with a parser of no types, the decorated type
    let p = ParserDecorator::with_types(Arc::new(EmptyParser), only_txt.clone());
    assert_eq!(only_txt, p.get_supported_types(&context));

    // with a parser with other types, still just the decorated type
    let p = ParserDecorator::with_types(dummy(&only_oct), only_txt.clone());
    assert_eq!(only_txt, p.get_supported_types(&context));

    // exclude removes if there
    let p = ParserDecorator::without_types(Arc::new(EmptyParser), only_txt.clone());
    assert!(p.get_supported_types(&context).is_empty());

    let p = ParserDecorator::without_types(dummy(&only_oct), only_txt.clone());
    assert_eq!(only_oct, p.get_supported_types(&context));

    let p = ParserDecorator::without_types(dummy(&both), only_txt.clone());
    assert_eq!(only_oct, p.get_supported_types(&context));

    // withMimeFilters with nothing to filter is the parser itself
    let e: Arc<dyn Parser> = Arc::new(EmptyParser);
    assert!(Arc::ptr_eq(
        &e,
        &ParserDecorator::with_mime_filters(Arc::clone(&e), None, Some(BTreeSet::new()))
    ));
}

const REF: &str = "http://127.0.0.1:9/";

// Java: ParseRecordExternalReferenceTest#testCapAndCount
#[test]
fn test_cap_and_count() {
    let record = ParseRecord::new_instance(Some(&ParseContext::new()));
    let mut m = Metadata::new();
    record.before_parse(&m);
    for i in 0..ParseRecord::MAX_EXTERNAL_REFERENCES + 5 {
        record.add_external_reference(&format!("{REF}{i}"), &mut m);
    }
    record.after_parse();
    assert_eq!(
        ParseRecord::MAX_EXTERNAL_REFERENCES as usize,
        m.get_values(&tika_core_properties::XML_EXTERNAL_REFERENCE)
            .len()
    );
    assert_eq!(
        Some(ParseRecord::MAX_EXTERNAL_REFERENCES + 5),
        m.get_int(&tika_core_properties::XML_EXTERNAL_REFERENCE_COUNT)
    );
    assert!(!record.is_external_reference_in_embedded());
}

// Java: ParseRecordExternalReferenceTest#testLongReferenceTruncated
#[test]
fn test_long_reference_truncated() {
    let record = ParseRecord::new_instance(Some(&ParseContext::new()));
    let mut m = Metadata::new();
    record.before_parse(&m);
    record.add_external_reference(&format!("{REF}{}", "x".repeat(5000)), &mut m);
    assert_eq!(
        1000,
        m.get(&tika_core_properties::XML_EXTERNAL_REFERENCE)
            .unwrap()
            .len()
    );
}

// Java: ParseRecordExternalReferenceTest#testOutsideAParseIsANoOp
#[test]
fn test_outside_a_parse_is_a_no_op() {
    let record = ParseRecord::new_instance(Some(&ParseContext::new()));
    let mut m = Metadata::new();
    record.add_external_reference(&format!("{REF}x"), &mut m);
    assert!(!record.is_external_reference_in_embedded());
    assert!(m.is_empty());
}

// Java: ParseRecordExternalReferenceTest#testNestedGoesToInnerAndFlagsEmbedded
#[test]
fn test_nested_goes_to_inner_and_flags_embedded() {
    let record = ParseRecord::new_instance(Some(&ParseContext::new()));
    let outer = Metadata::new();
    let mut inner = Metadata::new();
    record.before_parse(&outer);
    record.before_parse(&inner);
    record.add_external_reference(&format!("{REF}x"), &mut inner);
    record.after_parse();
    record.after_parse();
    assert_eq!(
        None,
        outer.get(&tika_core_properties::XML_EXTERNAL_REFERENCE)
    );
    assert_eq!(
        Some("http://127.0.0.1:9/x"),
        inner.get(&tika_core_properties::XML_EXTERNAL_REFERENCE)
    );
    assert!(record.is_external_reference_in_embedded());
}

#[test]
fn parse_record_defaults_and_limits() {
    let r = ParseRecord::new();
    assert_eq!(-1, r.get_max_embedded_depth());
    assert_eq!(-1, r.get_max_embedded_count());
    let mut ctx = ParseContext::new();
    ctx.set(Some(EmbeddedLimits::new(3, true, 7, false)));
    let r = ParseRecord::new_instance(Some(&ctx));
    assert_eq!(3, r.get_max_embedded_depth());
    assert_eq!(7, r.get_max_embedded_count());
    assert!(r.is_throw_on_max_depth());
    assert!(!r.is_throw_on_max_count());
    for _ in 0..150 {
        r.add_parser_class("a");
        r.add_warning("w");
    }
    assert_eq!(vec!["a"], r.get_parsers());
    assert_eq!(100, r.get_warnings().len());
}

#[test]
#[should_panic(expected = "exitEmbedded() without a matching enterEmbedded()")]
fn exit_embedded_without_enter_panics() {
    ParseRecord::new().exit_embedded();
}

// ---- dispatch and failure mapping ----

/// What a [`Failing`] parser does.
#[derive(Clone, Copy)]
enum Failure {
    ParserIo,
    StreamIo,
    ParserSax,
    HandlerSax,
    WriteLimit,
    Tika,
    Panic,
}

struct Failing(Failure);

impl Parser for Failing {
    fn get_supported_types(&self, _c: &ParseContext) -> BTreeSet<MediaType> {
        types(&[&TEXT_PLAIN])
    }
    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        _metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        match self.0 {
            Failure::ParserIo => Err(io::Error::other("parser's own").into()),
            Failure::StreamIo => {
                let mut buf = [0u8; 4];
                let _ = tis.read(&mut buf)?;
                Ok(())
            }
            Failure::ParserSax => Err(TikaError::sax("parser's sax")),
            Failure::HandlerSax | Failure::WriteLimit => {
                handler.characters("x")?;
                Ok(())
            }
            Failure::Tika => Err(TikaError::tika("as is")),
            Failure::Panic => panic!("parser bug"),
        }
    }
    fn class_name(&self) -> &'static str {
        "test.Failing"
    }
}

/// A stream that always fails.
struct Broken;

impl Read for Broken {
    fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::new(io::ErrorKind::UnexpectedEof, "stream broke"))
    }
}

impl InputStream for Broken {}

/// A handler whose characters fail.
struct FailingHandler;

impl ContentHandler for FailingHandler {
    fn characters(&mut self, _ch: &str) -> SaxResult {
        Err(TikaError::sax("handler's sax"))
    }
}

fn fail(f: Failure) -> TikaError {
    let composite = CompositeParser::new(registry(), vec![Arc::new(Failing(f))]);
    let mut metadata = Metadata::new();
    metadata.add(&http_headers::CONTENT_TYPE, "text/plain");
    let mut tis = match f {
        Failure::StreamIo => TikaInputStream::from_stream(Broken, None, None),
        _ => TikaInputStream::from_bytes(b"abc".to_vec()),
    };
    let mut write_out = WriteOutContentHandler::new(ToXmlContentHandler::new(), 0);
    let mut failing = FailingHandler;
    let handler: &mut dyn ContentHandler = match f {
        Failure::HandlerSax => &mut failing,
        _ => &mut write_out,
    };
    let e = composite
        .parse(&mut tis, handler, &mut metadata, &mut ParseContext::new())
        .unwrap_err();
    // parsed-by is recorded even on failure
    assert_eq!(
        vec!["test.Failing".to_string()],
        metadata.get_values(&tika_core_properties::TIKA_PARSED_BY)
    );
    e
}

#[test]
fn failures_map_like_java() {
    let e = fail(Failure::ParserIo);
    assert!(matches!(e, TikaError::Tika { .. }));
    assert_eq!(
        "TIKA-198: Illegal IOException from test.Failing",
        e.to_string()
    );

    // the stream's own failure passes through, untagged
    let e = fail(Failure::StreamIo);
    match e {
        TikaError::Io(io) => {
            assert_eq!(io::ErrorKind::UnexpectedEof, io.kind());
            assert_eq!("stream broke", io.to_string());
            assert!(!io.get_ref().unwrap().is::<tika_core::io::TaggedIoError>());
        }
        other => panic!("{other:?}"),
    }

    let e = fail(Failure::ParserSax);
    assert_eq!(
        "TIKA-237: Illegal SAXException from test.Failing",
        e.to_string()
    );

    // the handler's own failure passes through, untagged
    let e = fail(Failure::HandlerSax);
    assert!(matches!(e, TikaError::Sax { .. }));
    assert_eq!("handler's sax", e.to_string());

    let e = fail(Failure::WriteLimit);
    assert!(matches!(e, TikaError::WriteLimitReached { write_limit: 0 }));

    let e = fail(Failure::Tika);
    assert_eq!("as is", e.to_string());

    let e = fail(Failure::Panic);
    assert_eq!(
        "Unexpected RuntimeException from test.Failing",
        e.to_string()
    );
    let cause = std::error::Error::source(&e).unwrap();
    assert_eq!("parser bug", cause.to_string());
}

#[test]
fn dispatch_falls_back_and_records_parsers() {
    let composite = CompositeParser::new(
        registry(),
        vec![Arc::new(DummyParser {
            types: types(&[&MediaType::parse("application/xml").unwrap()]),
            metadata: vec![],
            xml_text: Some("xml!"),
        })],
    );
    assert_eq!(
        types(&[&MediaType::parse("application/xml").unwrap()]),
        composite.get_supported_types(&ParseContext::new())
    );
    // a subtype reaches the supertype's parser
    let mut metadata = Metadata::new();
    metadata.add(&http_headers::CONTENT_TYPE, "image/svg+xml");
    let mut out = ToXmlContentHandler::new();
    composite
        .parse(
            &mut TikaInputStream::from_bytes(Vec::new()),
            &mut out,
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap();
    assert!(out.as_string().contains("<body>xml!</body>"));
    assert_eq!(
        vec!["test.DummyParser".to_string()],
        metadata.get_values(&tika_core_properties::TIKA_PARSED_BY_FULL_SET)
    );

    // the override wins; an unknown type goes to the EmptyParser fallback
    let mut metadata = Metadata::new();
    metadata.add(&http_headers::CONTENT_TYPE, "application/pdf");
    let mut out = ToXmlContentHandler::new();
    composite
        .parse(
            &mut TikaInputStream::from_bytes(Vec::new()),
            &mut out,
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap();
    assert_eq!(
        vec!["org.apache.tika.parser.EmptyParser".to_string()],
        metadata.get_values(&tika_core_properties::TIKA_PARSED_BY)
    );
    assert!(out.as_string().contains("<body />"));

    let mut metadata = Metadata::new();
    metadata.add(&http_headers::CONTENT_TYPE, "application/pdf");
    metadata.set(
        &tika_core_properties::CONTENT_TYPE_PARSER_OVERRIDE,
        "text/xml",
    );
    let mut out = ToXmlContentHandler::new();
    composite
        .parse(
            &mut TikaInputStream::from_bytes(Vec::new()),
            &mut out,
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap();
    assert!(out.as_string().contains("xml!"));
}

#[test]
fn outermost_parse_reports_the_record() {
    let composite = CompositeParser::new(registry(), vec![Typed::arc(&[&TEXT_PLAIN])]);
    let mut context = ParseContext::new();
    let record = ParseRecord::new();
    record.add_warning("careful");
    record.add_exception(TikaError::tika("embedded broke"));
    record.set_write_limit_reached(true);
    let mut embedded = Metadata::new();
    embedded.add_str("found", "it");
    record.add_metadata(embedded);
    context.set(Some(record));
    let mut metadata = Metadata::new();
    metadata.add(&http_headers::CONTENT_TYPE, "text/plain");
    composite
        .parse(
            &mut TikaInputStream::from_bytes(Vec::new()),
            &mut BodyContentHandler::default(),
            &mut metadata,
            &mut context,
        )
        .unwrap();
    assert_eq!(
        Some("org.apache.tika.exception.TikaException: embedded broke\n"),
        metadata.get(&tika_core_properties::EMBEDDED_EXCEPTION)
    );
    assert_eq!(
        Some("careful"),
        metadata.get(&tika_core_properties::EMBEDDED_WARNING)
    );
    assert_eq!(
        Some(true),
        metadata.get_bool(&tika_core_properties::WRITE_LIMIT_REACHED)
    );
    assert_eq!(Some("it"), metadata.get("found"));
}

#[test]
fn set_parsers_limits_each_to_its_type() {
    let mut composite = CompositeParser::default();
    let p = Typed::arc(&[&TEXT_PLAIN, &OCTET_STREAM]);
    composite.set_parsers(HashMap::from([(TEXT_PLAIN.clone(), Arc::clone(&p))]));
    let map = composite.get_parsers(&ParseContext::new());
    assert_eq!(1, map.len());
    // the map holds the decorator, whose wrapped parser is p
    assert!(Arc::ptr_eq(
        &p,
        &map[&*TEXT_PLAIN].wrapped_parser().unwrap()
    ));
    // excluded by class name
    let c = CompositeParser::with_exclusions(
        MediaTypeRegistry::new(),
        vec![Arc::new(EmptyParser), Typed::arc(&[&TEXT_PLAIN])],
        &["org.apache.tika.parser.EmptyParser"],
    );
    assert_eq!(1, c.get_all_component_parsers().len());
}

// Java: ParserDecoratorTest#withFallback
#[test]
fn with_fallback() {
    use tika_core::parser::ErrorParser;
    let only_oct = types(&[&OCTET_STREAM]);
    let oct_and_text = types(&[&OCTET_STREAM, &TEXT_PLAIN]);
    let mut context = ParseContext::new();

    let p_fail: Arc<dyn Parser> = Arc::new(ErrorParser);
    let p_work: Arc<dyn Parser> = Arc::new(DummyParser {
        types: only_oct,
        metadata: Vec::new(),
        xml_text: Some("Fell back!"),
    });
    let p_nothing: Arc<dyn Parser> = Arc::new(EmptyParser);

    // Create a combination which will fail first
    let p = ParserDecorator::with_fallbacks(vec![p_fail, p_work.clone()], oct_and_text.clone());

    // Will claim to support the types given, not those on the child parsers
    assert_eq!(oct_and_text, p.get_supported_types(&context));

    // Parsing will make it to the second one
    let mut metadata = Metadata::new();
    let mut handler = BodyContentHandler::default();
    p.parse(
        &mut TikaInputStream::from_bytes(vec![0u8, 1, 2, 3, 4]),
        &mut handler,
        &mut metadata,
        &mut context,
    )
    .unwrap();
    assert_eq!("Fell back!", handler.as_string());

    // With a parser that will work with no output, will get nothing
    let p = ParserDecorator::with_fallbacks(vec![p_nothing, p_work], oct_and_text);
    let mut metadata = Metadata::new();
    let mut handler = BodyContentHandler::default();
    p.parse(
        &mut TikaInputStream::from_bytes(vec![0u8, 1, 2, 3, 4]),
        &mut handler,
        &mut metadata,
        &mut context,
    )
    .unwrap();
    assert_eq!("", handler.as_string());
}
