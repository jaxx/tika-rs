// SPDX-License-Identifier: Apache-2.0

//! Port of `BasicContentHandlerFactoryTest`. Java's `instanceof` checks on
//! the created handlers have no Rust counterpart (the factory returns
//! `Box<dyn ContentHandler>`) and are left out; the behaviour they stand
//! for is asserted.

use std::collections::BTreeSet;
use std::panic;

use tika_core::error::{TikaError, is_write_limit_reached};
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::mime::MediaType;
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{
    Attributes, BasicContentHandlerFactory, ContentHandler, ContentHandlerFactory, HandlerType,
    StreamingContentHandlerFactory, VALID_HANDLER_TYPE_NAMES, XHTML,
};

// default max char len (at least in WriteOutContentHandler is 100k)
const OVER_DEFAULT: usize = 120000;

fn assert_contains(needle: &str, haystack: &str) {
    assert!(
        haystack.contains(needle),
        "{needle} not found in:\n{haystack}"
    );
}

fn assert_not_contains(needle: &str, haystack: &str) {
    assert!(!haystack.contains(needle), "{needle} found in:\n{haystack}");
}

/// Writes a title and `chars_to_write` `a`s.
struct MockParser {
    chars_to_write: usize,
}

impl MockParser {
    fn new(chars_to_write: usize) -> Self {
        MockParser { chars_to_write }
    }
}

impl Parser for MockParser {
    fn get_supported_types(&self, _c: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::new()
    }

    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        _metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let empty = Attributes::new();
        handler.start_document()?;
        handler.start_prefix_mapping("", XHTML)?;
        handler.start_element(XHTML, "html", "html", &empty)?;
        handler.start_element(XHTML, "head", "head", &empty)?;
        // Java's qName quirk: "head" for the title
        handler.start_element(XHTML, "title", "head", &empty)?;
        handler.characters("This is the title")?;
        handler.end_element(XHTML, "title", "head")?;
        handler.end_element(XHTML, "head", "head")?;
        handler.start_element(XHTML, "body", "body", &empty)?;
        handler.characters(&"a".repeat(self.chars_to_write))?;
        handler.end_element(XHTML, "body", "body")?;
        handler.end_element(XHTML, "html", "html")?;
        handler.end_document()
    }
}

fn parse(p: &MockParser, handler: &mut dyn ContentHandler) -> Result<(), TikaError> {
    p.parse(
        &mut TikaInputStream::from_bytes(Vec::new()),
        handler,
        &mut Metadata::new(),
        &mut ParseContext::new(),
    )
}

fn assert_write_limit_reached(p: &MockParser, handler: &mut dyn ContentHandler) {
    match parse(p, handler) {
        Err(e) if is_write_limit_reached(&e) => {}
        other => panic!("WriteLimitReached: {other:?}"),
    }
}

/// The output-stream variant: what reaches `os`.
fn stream_output(type_: HandlerType, limit: i32, p: &MockParser, expect_limit: bool) -> String {
    let mut os: Vec<u8> = Vec::new();
    {
        let mut handler = BasicContentHandlerFactory::new(type_, limit)
            .create_handler_for_stream(Box::new(&mut os), "UTF-8")
            .unwrap();
        if expect_limit {
            assert_write_limit_reached(p, &mut handler);
        } else {
            parse(p, &mut handler).unwrap();
        }
    }
    String::from_utf8(os).unwrap()
}

// Java: BasicContentHandlerFactoryTest#testParseHandlerTypeNullYieldsDefault
#[test]
fn test_parse_handler_type_null_yields_default() {
    assert_eq!(
        Some(HandlerType::Xml),
        BasicContentHandlerFactory::parse_handler_type(None, Some(HandlerType::Xml))
    );
}

// Java: BasicContentHandlerFactoryTest#testParseHandlerTypeAliases
#[test]
fn test_parse_handler_type_aliases() {
    for name in ["text", "txt", "TEXT"] {
        assert_eq!(
            Some(HandlerType::Text),
            BasicContentHandlerFactory::parse_handler_type(Some(name), None),
            "{name}"
        );
    }
    for name in ["markdown", "md", "MD"] {
        assert_eq!(
            Some(HandlerType::Markdown),
            BasicContentHandlerFactory::parse_handler_type(Some(name), None),
            "{name}"
        );
    }
    assert_eq!(
        Some(HandlerType::Ignore),
        BasicContentHandlerFactory::parse_handler_type(Some("ignore"), None)
    );
}

// Java: BasicContentHandlerFactoryTest#testParseHandlerTypeUnknownThrows
#[test]
fn test_parse_handler_type_unknown_throws() {
    let err = panic::catch_unwind(|| {
        BasicContentHandlerFactory::parse_handler_type(Some("txet"), Some(HandlerType::Xml))
    })
    .unwrap_err();
    let message = err.downcast_ref::<String>().unwrap();
    assert_contains("txet", message);
    assert_contains(VALID_HANDLER_TYPE_NAMES, message);
}

// Java: BasicContentHandlerFactoryTest#testIgnore
#[test]
fn test_ignore() {
    let p = MockParser::new(OVER_DEFAULT);
    let mut handler = BasicContentHandlerFactory::new(HandlerType::Ignore, -1).create_handler(None);
    parse(&p, &mut handler).unwrap();
    assert_eq!("", handler.as_string());

    // no write limit error
    let p = MockParser::new(100);
    let mut handler = BasicContentHandlerFactory::new(HandlerType::Ignore, 5).create_handler(None);
    parse(&p, &mut handler).unwrap();
    assert_eq!("", handler.as_string());
}

// Java: BasicContentHandlerFactoryTest#testText
#[test]
fn test_text() {
    let type_ = HandlerType::Text;
    let p = MockParser::new(OVER_DEFAULT);
    let mut handler = BasicContentHandlerFactory::new(type_, -1).create_handler(None);
    parse(&p, &mut handler).unwrap();
    let extracted = handler.as_string();
    assert_contains("This is the title", &extracted);
    assert_contains("aaaaaaaaaa", &extracted);
    assert_not_contains("<body", &extracted);
    assert_not_contains("<html", &extracted);
    assert!(extracted.len() > 110000);

    // write limit
    let p = MockParser::new(10);
    let mut handler = BasicContentHandlerFactory::new(type_, 5).create_handler(None);
    assert_write_limit_reached(&p, &mut handler);
    let extracted = handler.as_string();
    assert_contains("This ", &extracted);
    assert_not_contains("aaaa", &extracted);

    // output stream
    let out = stream_output(type_, -1, &MockParser::new(OVER_DEFAULT), false);
    assert_contains("This is the title", &out);
    assert_contains("aaaaaaaaaa", &out);
    assert!(out.len() > 110000);
    assert_not_contains("<body", &out);
    assert_not_contains("<html", &out);

    // when writing to a stream and the limit is reached, nothing is written
    assert_eq!(0, stream_output(type_, 5, &MockParser::new(10), true).len());
}

// Java: BasicContentHandlerFactoryTest#testHTML
#[test]
fn test_html() {
    let type_ = HandlerType::Html;
    let p = MockParser::new(OVER_DEFAULT);
    let mut handler = BasicContentHandlerFactory::new(type_, -1).create_handler(None);
    parse(&p, &mut handler).unwrap();
    let extracted = handler.as_string();
    assert_contains("<head><title>This is the title", &extracted);
    assert_contains("aaaaaaaaaa", &extracted);
    assert!(extracted.len() > 110000);

    let p = MockParser::new(10);
    let mut handler = BasicContentHandlerFactory::new(type_, 5).create_handler(None);
    assert_write_limit_reached(&p, &mut handler);
    let extracted = handler.as_string();
    assert_contains("This ", &extracted);
    assert_not_contains("aaaa", &extracted);

    let out = stream_output(type_, -1, &MockParser::new(OVER_DEFAULT), false);
    assert_contains("This is the title", &out);
    assert_contains("aaaaaaaaaa", &out);
    assert_contains("<body", &out);
    assert_contains("<html", &out);
    assert!(out.len() > 110000);

    assert_eq!(0, stream_output(type_, 5, &MockParser::new(10), true).len());
}

// Java: BasicContentHandlerFactoryTest#testXML (which, as Java, uses the
// HTML type)
#[test]
fn test_xml() {
    let type_ = HandlerType::Html;
    let p = MockParser::new(OVER_DEFAULT);
    let mut handler = BasicContentHandlerFactory::new(type_, -1).create_handler(None);
    parse(&p, &mut handler).unwrap();
    let extracted = handler.as_string();
    assert_contains("<head><title>This is the title", &extracted);
    assert_contains("aaaaaaaaaa", &extracted);
    assert!(handler.as_string().len() > 110000);

    let p = MockParser::new(10);
    let mut handler = BasicContentHandlerFactory::new(type_, 5).create_handler(None);
    assert_write_limit_reached(&p, &mut handler);
    let extracted = handler.as_string();
    assert_contains("This ", &extracted);
    assert_not_contains("aaaa", &extracted);

    let out = stream_output(type_, -1, &MockParser::new(OVER_DEFAULT), false);
    assert_contains("This is the title", &out);
    assert_contains("aaaaaaaaaa", &out);
    assert_contains("<body", &out);
    assert_contains("<html", &out);
    assert!(out.len() > 110000);

    assert_eq!(0, stream_output(type_, 5, &MockParser::new(10), true).len());
}

// Java: BasicContentHandlerFactoryTest#testBody
#[test]
fn test_body() {
    let type_ = HandlerType::Body;
    let p = MockParser::new(OVER_DEFAULT);
    let mut handler = BasicContentHandlerFactory::new(type_, -1).create_handler(None);
    parse(&p, &mut handler).unwrap();
    let extracted = handler.as_string();
    assert_not_contains("title", &extracted);
    assert_contains("aaaaaaaaaa", &extracted);
    assert!(extracted.len() > 110000);

    let p = MockParser::new(10);
    let mut handler = BasicContentHandlerFactory::new(type_, 5).create_handler(None);
    assert_write_limit_reached(&p, &mut handler);
    let extracted = handler.as_string();
    assert_not_contains("This ", &extracted);
    assert_contains("aaaa", &extracted);

    let out = stream_output(type_, -1, &MockParser::new(OVER_DEFAULT), false);
    assert_not_contains("title", &out);
    assert_contains("aaaaaaaaaa", &out);
    assert_not_contains("<body", &out);
    assert_not_contains("<html", &out);
    assert!(out.len() > 110000);

    assert_eq!(0, stream_output(type_, 5, &MockParser::new(10), true).len());
}

#[test]
fn test_type_names_and_limits() {
    let f = BasicContentHandlerFactory::new_instance(HandlerType::Xml, None);
    assert_eq!("XML", f.handler_type_name());
    // the default limits: none, not throwing
    assert_eq!(
        BasicContentHandlerFactory::with_options(HandlerType::Xml, -1, false),
        f
    );
    assert_eq!(
        HandlerType::Markdown,
        BasicContentHandlerFactory::default().get_type()
    );
    let limiter = f.as_write_limiter().unwrap();
    assert_eq!(-1, limiter.get_write_limit());
    assert!(!limiter.is_throw_on_write_limit_reached());
}
