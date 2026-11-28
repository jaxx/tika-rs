// SPDX-License-Identifier: Apache-2.0

//! `MultipleParserTest` (`FallbackParser`, `SupplementingParser`), plus
//! the parts Java leaves as TODO: error details under every policy, a
//! handler per parser from a factory, the stream rewound between parsers,
//! and how a stopping parser's failure is raised.

use std::collections::BTreeSet;
use std::io::Read;
use std::sync::{Arc, Mutex};

use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::java::io::ByteArrayInputStream;
use tika_core::metadata::{Metadata, tika_core_properties};
use tika_core::mime::{MediaType, OCTET_STREAM, TEXT_PLAIN};
use tika_core::parser::multiple::{
    AbstractMultipleParser, FallbackParser, MetadataPolicy, MultipleParserHooks,
    SupplementingParser,
};
use tika_core::parser::{EmptyParser, ErrorParser, ParseContext, Parser};
use tika_core::sax::{
    BasicContentHandlerFactory, BodyContentHandler, ContentHandler, ContentHandlerFactory,
    DefaultHandler, HandlerType, XhtmlContentHandler,
};

const DUMMY: &str = "org.apache.tika.parser.DummyParser";
const ERROR: &str = "org.apache.tika.parser.ErrorParser";
const EMPTY: &str = "org.apache.tika.parser.EmptyParser";

/// Java's test `DummyParser`: adds fixed metadata, writes the text.
struct DummyParser {
    types: BTreeSet<MediaType>,
    metadata: Vec<(&'static str, &'static str)>,
    xml_text: Option<&'static str>,
}

impl Parser for DummyParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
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
        DUMMY
    }
}

fn only_oct() -> BTreeSet<MediaType> {
    BTreeSet::from([OCTET_STREAM.clone()])
}

fn dummy(metadata: &[(&'static str, &'static str)], text: &'static str) -> Arc<dyn Parser> {
    Arc::new(DummyParser {
        types: only_oct(),
        metadata: metadata.to_vec(),
        xml_text: Some(text),
    })
}

fn input() -> TikaInputStream {
    TikaInputStream::from_bytes(vec![0u8, 1, 2, 3, 4])
}

/// Parses with a fresh body handler and metadata: (text, metadata).
fn run(p: &dyn Parser, context: &mut ParseContext) -> (String, Metadata) {
    let mut metadata = Metadata::new();
    let mut handler = BodyContentHandler::default();
    p.parse(&mut input(), &mut handler, &mut metadata, context)
        .unwrap();
    (handler.as_string(), metadata)
}

fn used_parsers(metadata: &Metadata) -> Vec<String> {
    metadata
        .get_values(&tika_core_properties::TIKA_PARSED_BY)
        .to_vec()
}

// Java: MultipleParserTest#testMimeTypeSupported
#[test]
fn test_mime_type_supported() {
    // Java's test is a TODO; the offered types are every parser's
    let text: Arc<dyn Parser> = Arc::new(DummyParser {
        types: BTreeSet::from([TEXT_PLAIN.clone()]),
        metadata: Vec::new(),
        xml_text: None,
    });
    let p = FallbackParser::new(
        None,
        MetadataPolicy::DiscardAll,
        vec![dummy(&[], "x"), text, Arc::new(ErrorParser)],
    );
    let octet_and_text: BTreeSet<MediaType> = [OCTET_STREAM.clone(), TEXT_PLAIN.clone()].into();
    assert_eq!(octet_and_text, p.get_supported_types(&ParseContext::new()));
}

// Java: MultipleParserTest#testFallback
#[test]
fn test_fallback() {
    let mut context = ParseContext::new();
    let p_fail: Arc<dyn Parser> = Arc::new(ErrorParser);
    let p_content = dummy(&[], "Fell back!");
    let p_nothing: Arc<dyn Parser> = Arc::new(EmptyParser);

    // With only one parser defined, works as normal
    let p = FallbackParser::new(None, MetadataPolicy::DiscardAll, vec![p_content.clone()]);
    let (text, metadata) = run(&p, &mut context);
    assert_eq!("Fell back!", text);
    assert_eq!(vec![DUMMY], used_parsers(&metadata));

    // With a failing parser, will go to the working one
    let p = FallbackParser::new(
        None,
        MetadataPolicy::DiscardAll,
        vec![p_fail.clone(), p_content.clone()],
    );
    let (text, metadata) = run(&p, &mut context);
    assert_eq!("Fell back!", text);
    assert_eq!(vec![ERROR, DUMMY], used_parsers(&metadata));
    // Check we got an exception
    assert!(
        metadata
            .get(&tika_core_properties::EMBEDDED_EXCEPTION)
            .is_some()
    );
    assert_eq!(
        Some(ERROR),
        metadata.get(&tika_core_properties::EMBEDDED_PARSER)
    );

    // Won't go past a working parser to a second one, stops after one works
    let p = FallbackParser::new(
        None,
        MetadataPolicy::DiscardAll,
        vec![p_fail, p_content, p_nothing],
    );
    let (text, metadata) = run(&p, &mut context);
    assert_eq!("Fell back!", text);
    assert_eq!(vec![ERROR, DUMMY], used_parsers(&metadata));
}

fn supplementing(policy: MetadataPolicy) -> SupplementingParser {
    let p_content1 = dummy(&[("T1", "Test1"), ("TBoth", "Test1")], "Fell back 1!");
    let p_content2 = dummy(&[("T2", "Test2"), ("TBoth", "Test2")], "Fell back 2!");
    SupplementingParser::new(
        None,
        policy,
        vec![
            Arc::new(ErrorParser),
            p_content1,
            p_content2,
            Arc::new(EmptyParser),
        ],
    )
}

// Java: MultipleParserTest#testSupplemental
#[test]
fn test_supplemental() {
    let mut context = ParseContext::new();

    // Supplemental doesn't support DISCARD
    let discard = std::panic::catch_unwind(|| {
        SupplementingParser::new(None, MetadataPolicy::DiscardAll, Vec::new())
    });
    let message = discard.unwrap_err();
    assert_eq!(
        Some(&"Unsupported policy for SupplementingParser: DISCARD_ALL".to_string()),
        message.downcast_ref::<String>()
    );

    // With only one parser defined, works as normal
    let p = SupplementingParser::new(
        None,
        MetadataPolicy::FirstWins,
        vec![dummy(
            &[("T1", "Test1"), ("TBoth", "Test1")],
            "Fell back 1!",
        )],
    );
    let (text, metadata) = run(&p, &mut context);
    assert_eq!("Fell back 1!", text);
    assert_eq!(Some("Test1"), metadata.get("T1"));
    assert_eq!(Some("Test1"), metadata.get("TBoth"));
    assert_eq!(vec![DUMMY], used_parsers(&metadata));

    // First Wins
    let (text, metadata) = run(&supplementing(MetadataPolicy::FirstWins), &mut context);
    assert_eq!("Fell back 1!Fell back 2!", text);
    assert_eq!(Some("Test1"), metadata.get("T1"));
    assert_eq!(Some("Test2"), metadata.get("T2"));
    assert_eq!(Some("Test1"), metadata.get("TBoth"));
    assert_eq!(vec![ERROR, DUMMY, EMPTY], used_parsers(&metadata));

    // Last Wins
    let (text, metadata) = run(&supplementing(MetadataPolicy::LastWins), &mut context);
    assert_eq!("Fell back 1!Fell back 2!", text);
    assert_eq!(Some("Test1"), metadata.get("T1"));
    assert_eq!(Some("Test2"), metadata.get("T2"));
    assert_eq!(Some("Test2"), metadata.get("TBoth"));
    assert_eq!(vec![ERROR, DUMMY, EMPTY], used_parsers(&metadata));

    // Merge
    let (text, metadata) = run(&supplementing(MetadataPolicy::KeepAll), &mut context);
    assert_eq!("Fell back 1!Fell back 2!", text);
    assert_eq!(Some("Test1"), metadata.get("T1"));
    assert_eq!(Some("Test2"), metadata.get("T2"));
    assert_eq!(["Test1", "Test2"], metadata.get_values("TBoth"));
    assert_eq!(vec![ERROR, DUMMY, EMPTY], used_parsers(&metadata));
}

/// Java's TODO: the error details come through whatever the policy.
#[test]
fn error_details_under_every_policy() {
    for policy in SupplementingParser::ALLOWED_POLICIES {
        let (_, metadata) = run(&supplementing(policy), &mut ParseContext::new());
        assert_eq!(
            Some(ERROR),
            metadata.get(&tika_core_properties::EMBEDDED_PARSER),
            "{policy}"
        );
        let exception = metadata
            .get(&tika_core_properties::EMBEDDED_EXCEPTION)
            .unwrap();
        assert!(
            exception.starts_with("org.apache.tika.exception.TikaException: Parse error"),
            "{policy}: {exception}"
        );
    }
}

/// Records each handler's text, to see that every parser got its own.
#[derive(Debug, Default)]
struct RecordingFactory {
    texts: Arc<Mutex<Vec<Arc<Mutex<String>>>>>,
}

struct Recording(Arc<Mutex<String>>);

impl ContentHandler for Recording {
    fn characters(&mut self, ch: &str) -> tika_core::sax::SaxResult {
        self.0.lock().unwrap().push_str(ch);
        Ok(())
    }
}

impl ContentHandlerFactory for RecordingFactory {
    fn create_handler(&self, _context: Option<&ParseContext>) -> Box<dyn ContentHandler> {
        let text = Arc::new(Mutex::new(String::new()));
        self.texts.lock().unwrap().push(text.clone());
        Box::new(Recording(text))
    }
}

/// Java's TODO: each parser gets its own handler from a factory.
#[test]
fn handler_per_parser_from_a_factory() {
    let p = supplementing(MetadataPolicy::FirstWins);
    let factory = RecordingFactory::default();
    let mut metadata = Metadata::new();
    p.parse_with_factory(
        &mut input(),
        &factory,
        &mut metadata,
        &mut ParseContext::new(),
    )
    .unwrap();
    let texts: Vec<String> = factory
        .texts
        .lock()
        .unwrap()
        .iter()
        .map(|t| t.lock().unwrap().clone())
        .collect();
    assert_eq!(vec!["", "Fell back 1!", "Fell back 2!", ""], texts);
    // a factory from the port works too
    let basic = BasicContentHandlerFactory::new(HandlerType::Text, -1);
    p.parse_with_factory(
        &mut input(),
        &basic,
        &mut Metadata::new(),
        &mut ParseContext::new(),
    )
    .unwrap();
}

/// Reads the whole stream and writes it as text.
struct EchoParser;

impl Parser for EchoParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::new()
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        _metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let mut s = String::new();
        tis.read_to_string(&mut s)?;
        handler.characters(&s)?;
        Ok(())
    }

    fn class_name(&self) -> &'static str {
        "EchoParser"
    }
}

/// Appends the text it is given.
#[derive(Default)]
struct Collect(String);

impl ContentHandler for Collect {
    fn characters(&mut self, ch: &str) -> tika_core::sax::SaxResult {
        self.0.push_str(ch);
        Ok(())
    }
}

#[test]
fn stream_is_rewound_between_parsers() {
    let p = SupplementingParser::new(
        None,
        MetadataPolicy::KeepAll,
        vec![Arc::new(EchoParser), Arc::new(EchoParser)],
    );
    // a stream-backed source, which needs rewinding enabled
    let mut tis =
        TikaInputStream::from_stream(ByteArrayInputStream::new(b"abc".to_vec()), None, None);
    let mut handler = Collect::default();
    p.parse(
        &mut tis,
        &mut handler,
        &mut Metadata::new(),
        &mut ParseContext::new(),
    )
    .unwrap();
    assert_eq!("abcabc", handler.0);
}

/// Stops after the first parser, failed or not.
#[derive(Debug)]
struct StopAtFirst;

impl MultipleParserHooks for StopAtFirst {
    fn class_name(&self) -> &'static str {
        "StopAtFirst"
    }

    fn parser_completed(
        &self,
        _parser: &dyn Parser,
        _metadata: &mut Metadata,
        _handler: &mut dyn ContentHandler,
        _context: &mut ParseContext,
        _failure: Option<&TikaError>,
    ) -> bool {
        false
    }
}

struct PanicParser;

impl Parser for PanicParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::new()
    }

    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        _handler: &mut dyn ContentHandler,
        _metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        panic!("boom")
    }

    fn class_name(&self) -> &'static str {
        "PanicParser"
    }
}

#[test]
fn stopping_failure_is_raised() {
    // a TikaException as itself
    let p = AbstractMultipleParser::with_hooks(
        StopAtFirst,
        None,
        MetadataPolicy::KeepAll,
        vec![Arc::new(ErrorParser), dummy(&[], "never")],
    );
    let mut metadata = Metadata::new();
    let e = p
        .parse(
            &mut input(),
            &mut DefaultHandler,
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap_err();
    assert!(matches!(e, TikaError::Tika { .. }));
    assert_eq!("Parse error", e.to_string());
    assert_eq!(vec![ERROR], used_parsers(&metadata));

    // an unchecked one wrapped
    let p = AbstractMultipleParser::with_hooks(
        StopAtFirst,
        None,
        MetadataPolicy::KeepAll,
        vec![Arc::new(PanicParser)],
    );
    let e = p
        .parse(
            &mut input(),
            &mut DefaultHandler,
            &mut Metadata::new(),
            &mut ParseContext::new(),
        )
        .unwrap_err();
    assert_eq!(
        "Unexpected RuntimeException from PanicParser",
        e.to_string()
    );
    assert_eq!("boom", std::error::Error::source(&e).unwrap().to_string());
}

/// As Java (checked against Tika 4): a second failure records a second
/// value for the single-valued `tk:exception:embedded-parser` on the
/// caller's metadata, which throws `PropertyTypeException` (a panic here).
#[test]
#[should_panic(expected = "tk:exception:embedded-parser : SIMPLE")]
fn two_failures_overflow_the_embedded_parser_key() {
    let p = FallbackParser::new(
        None,
        MetadataPolicy::KeepAll,
        vec![Arc::new(ErrorParser), Arc::new(ErrorParser)],
    );
    run(&p, &mut ParseContext::new());
}

#[test]
fn class_names() {
    let parsers: Vec<Arc<dyn Parser>> = vec![Arc::new(ErrorParser)];
    assert_eq!(
        "org.apache.tika.parser.multiple.FallbackParser",
        FallbackParser::new(None, MetadataPolicy::KeepAll, parsers.clone()).class_name()
    );
    assert_eq!(
        "org.apache.tika.parser.multiple.SupplementingParser",
        SupplementingParser::new(None, MetadataPolicy::KeepAll, parsers).class_name()
    );
}
