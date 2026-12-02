// SPDX-License-Identifier: Apache-2.0

//! Port of `TXTParserTest`.

mod common;

use common::*;
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties as tcp};
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{
    BodyContentHandler, ContentHandler, DefaultHandler, SaxResult, WriteOutContentHandler,
};
use tika_parser_text::TXTParser;

/// `new TXTParser()` on the module's test class path.
fn parser() -> TXTParser {
    TXTParser::with_encoding_detector(encoding_detector())
}

fn parse(bytes: &[u8], handler: &mut dyn ContentHandler, metadata: &mut Metadata) {
    let mut tis = TikaInputStream::from_bytes(bytes.to_vec());
    parser()
        .parse(&mut tis, handler, metadata, &mut ParseContext::new())
        .unwrap();
}

fn content_type(metadata: &Metadata) -> Option<&str> {
    metadata.get(&*http_headers::CONTENT_TYPE)
}

// Java: TXTParserTest#testEnglishText
#[test]
fn test_english_text() {
    let text = "Hello, World! This is simple UTF-8 text content written in English to test \
                autodetection of both the character encoding and the language of the input \
                stream.";
    let mut metadata = Metadata::new();
    let mut handler = WriteOutContentHandler::default();
    parse(&latin1(text), &mut handler, &mut metadata);
    let content = handler.as_string();
    assert_eq!(
        Some("text/plain; charset=windows-1252"),
        content_type(&metadata)
    );
    // TIKA-501: no language detection
    assert_eq!(None, metadata.get(&*http_headers::CONTENT_LANGUAGE));
    assert_eq!(None, metadata.get(&*tcp::LANGUAGE));
    for s in ["Hello", "World", "autodetection", "stream"] {
        assert_contains(s, &content);
    }
}

// Java: TXTParserTest#testUTF8Text
#[test]
fn test_utf8_text() {
    let text = "I\u{00F1}t\u{00EB}rn\u{00E2}ti\u{00F4}n\u{00E0}liz\u{00E6}ti\u{00F8}n";
    let mut handler = BodyContentHandler::default();
    let mut metadata = Metadata::new();
    parse(text.as_bytes(), &mut handler, &mut metadata);
    assert_eq!(Some("text/plain; charset=UTF-8"), content_type(&metadata));
    assert_eq!(
        Some("UTF-8"),
        metadata.get(&*http_headers::CONTENT_ENCODING)
    );
    assert_contains(text, &handler.as_string());
}

// Java: TXTParserTest#testEmptyText
#[test]
fn test_empty_text() {
    let mut handler = BodyContentHandler::default();
    let mut metadata = Metadata::new();
    parse(&[], &mut handler, &mut metadata);
    assert_eq!(
        Some("text/plain; charset=windows-1252"),
        content_type(&metadata)
    );
    assert_eq!("\n", handler.as_string());
}

// Java: TXTParserTest#testLatinDetectionHeuristics
#[test]
fn test_latin_detection_heuristics() {
    let mut metadata = Metadata::new();
    parse(b"test\r\n", &mut DefaultHandler, &mut metadata);
    assert_eq!(
        Some("text/plain; charset=windows-1252"),
        content_type(&metadata)
    );
    assert_eq!(
        Some("MojibusterEncodingDetector"),
        metadata.get(&*tcp::ENCODING_DETECTOR)
    );
    assert_eq!(Some("windows-1252"), metadata.get(&*tcp::DETECTED_ENCODING));
    let mut metadata = Metadata::new();
    parse(b"test\n", &mut DefaultHandler, &mut metadata);
    assert_eq!(
        Some("text/plain; charset=windows-1252"),
        content_type(&metadata)
    );
}

/// `BodyContentHandler` without the XHTML handler's added whitespace.
struct NoIgnorableWhitespace(BodyContentHandler<'static>);

impl ContentHandler for NoIgnorableWhitespace {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut self.0)
    }

    fn ignorable_whitespace(&mut self, _ch: &str) -> SaxResult {
        Ok(())
    }
}

fn assert_extract_text(msg: &str, expected: &str, input: &[u8]) {
    let mut handler = NoIgnorableWhitespace(BodyContentHandler::default());
    parse(input, &mut handler, &mut Metadata::new());
    assert_eq!(expected, handler.0.as_string(), "{msg}");
}

// Java: TXTParserTest#testDropByteOrderMark
#[test]
fn test_drop_byte_order_mark() {
    assert_extract_text("UTF-8 BOM", "test", b"\xEF\xBB\xBFtest");
    assert_extract_text("UTF-16 BE BOM", "test", b"\xFE\xFF\0t\0e\0s\0t");
    assert_extract_text("UTF-16 LE BOM", "test", b"\xFF\xFEt\0e\0s\0t\0");
}

// Java: TXTParserTest#testUseIncomingCharsetAsHint
#[test]
fn test_use_incoming_charset_as_hint() {
    let test2 = latin1("the name is \u{00e1}ndre");
    let mut metadata = Metadata::new();
    parse(&test2, &mut BodyContentHandler::default(), &mut metadata);
    assert_eq!(
        Some("text/plain; charset=windows-1252"),
        content_type(&metadata)
    );
    assert_eq!(
        Some("windows-1252"),
        metadata.get(&*http_headers::CONTENT_ENCODING)
    );
    metadata.set(
        &http_headers::CONTENT_TYPE,
        "text/plain; charset=ISO-8859-15",
    );
    parse(&test2, &mut BodyContentHandler::default(), &mut metadata);
    assert_eq!(
        Some("text/plain; charset=ISO-8859-15"),
        content_type(&metadata)
    );
    assert_eq!(
        Some("ISO-8859-15"),
        metadata.get(&*http_headers::CONTENT_ENCODING)
    );
}

// Java: TXTParserTest#testUsingCharsetInContentTypeHeader
#[test]
fn test_using_charset_in_content_type_header() {
    let test2 = latin1("the name is \u{00e1}ndre");
    let mut metadata = Metadata::new();
    parse(&test2, &mut BodyContentHandler::default(), &mut metadata);
    parse(&test2, &mut BodyContentHandler::default(), &mut metadata);
    assert_eq!(
        Some("text/plain; charset=windows-1252"),
        content_type(&metadata)
    );
    assert_eq!(
        Some("windows-1252"),
        metadata.get(&*http_headers::CONTENT_ENCODING)
    );
    let mut metadata = Metadata::new();
    metadata.set(
        &http_headers::CONTENT_TYPE,
        "text/html; charset=ISO-8859-15",
    );
    parse(&test2, &mut BodyContentHandler::default(), &mut metadata);
    assert_eq!(
        Some("text/html; charset=ISO-8859-15"),
        content_type(&metadata)
    );
    assert_eq!(
        Some("ISO-8859-15"),
        metadata.get(&*http_headers::CONTENT_ENCODING)
    );
}

// Java: TXTParserTest#testRetainIncomingLanguage
#[test]
fn test_retain_incoming_language() {
    let mut metadata = Metadata::new();
    metadata.set(&tcp::LANGUAGE, "en");
    parse(
        b"Simple Content",
        &mut BodyContentHandler::default(),
        &mut metadata,
    );
    assert_eq!(Some("en"), metadata.get(&*tcp::LANGUAGE));
}

fn parse_file(name: &str) -> Metadata {
    let mut metadata = Metadata::new();
    let mut tis = TikaInputStream::from_path(&test_document(name)).unwrap();
    parser()
        .parse(
            &mut tis,
            &mut WriteOutContentHandler::default(),
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap();
    metadata
}

// Java: TXTParserTest#testCP866
#[test]
fn test_cp866() {
    let metadata = parse_file("russian.cp866.txt");
    assert_eq!(Some("text/plain; charset=IBM866"), content_type(&metadata));
}

// Java: TXTParserTest#testEBCDIC_CP500
#[test]
fn test_ebcdic_cp500() {
    let metadata = parse_file("english.cp500.txt");
    assert_eq!(Some("text/plain; charset=IBM500"), content_type(&metadata));
    // not too eager on short blocks of text
    let mut metadata = Metadata::new();
    parse(
        b"<html><body>hello world</body></html>",
        &mut WriteOutContentHandler::default(),
        &mut metadata,
    );
    assert_eq!(
        Some("text/plain; charset=windows-1252"),
        content_type(&metadata)
    );
}

// Java: TXTParserTest#testCharsetDetectionWithShortSnipet
#[test]
fn test_charset_detection_with_short_snipet() {
    let mut metadata = Metadata::new();
    parse(
        b"Hello, World!",
        &mut BodyContentHandler::default(),
        &mut metadata,
    );
    assert_eq!(
        Some("text/plain; charset=windows-1252"),
        content_type(&metadata)
    );
    // TIKA-868: a charset in the metadata is what comes back
    metadata.set(
        &http_headers::CONTENT_TYPE,
        "application/binary; charset=UTF-8",
    );
    parse(
        b"Hello, World!",
        &mut BodyContentHandler::default(),
        &mut metadata,
    );
    assert_eq!(
        Some("application/binary; charset=UTF-8"),
        content_type(&metadata)
    );
}

// Java: TXTParserTest#testSubclassingMimeTypesRemain
#[test]
fn test_subclassing_mime_types_remain() {
    let r = get_xml_file("testVCalendar.vcs", default_auto_detect_parser().as_ref());
    assert_eq!(
        Some("text/x-vcalendar; charset=windows-1252"),
        content_type(&r.metadata)
    );
}
