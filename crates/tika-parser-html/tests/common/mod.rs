// SPDX-License-Identifier: Apache-2.0

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tika_core::detect::{DefaultEncodingDetector, EncodingDetector, tika_core_encoding_detectors};
use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, tika_core_properties as tcp};
use tika_core::parser::{
    AutoDetectParser, DefaultParser, ParseContext, Parser, RecursiveParserWrapper,
};
use tika_core::sax::{
    BasicContentHandlerFactory, BodyContentHandler, ContentHandler, HandlerType,
    RecursiveParserWrapperHandler, ToXmlContentHandler,
};

/// The `DefaultEncodingDetector` Java's `new JSoupParser()` builds on the
/// module's test class path: tika-app's chain.
pub fn encoding_detector() -> Arc<dyn EncodingDetector> {
    let mut detectors = tika_encoding_detector_html::encoding_detectors();
    detectors.extend(tika_encoding_detector_mojibuster::encoding_detectors());
    detectors.extend(tika_ml_junkdetect::encoding_detectors());
    detectors.extend(tika_core_encoding_detectors());
    Arc::new(DefaultEncodingDetector::with_detectors(detectors, &[]))
}

/// `new JSoupParser()` on the module's test class path.
pub fn jsoup_parser() -> tika_parser_html::JSoupParser {
    tika_parser_html::JSoupParser::with_encoding_detector(encoding_detector())
}

/// The parsers on the module's test class path: this module's and the
/// text module's.
pub fn module_parsers() -> Vec<Arc<dyn Parser>> {
    let mut parsers = tika_parser_html::parsers();
    parsers.extend(tika_parser_text::parsers());
    parsers
}

/// An `AutoDetectParser` over a `DefaultParser` of `parsers`, the encoding
/// detector injected (`TikaLoader.loadAutoDetectParser()`).
pub fn auto_detect_parser(parsers: Vec<Arc<dyn Parser>>) -> Arc<dyn Parser> {
    let default_parser =
        DefaultParser::with_encoding_detector(None, parsers, Some(encoding_detector()), &[]);
    Arc::new(AutoDetectParser::with_parsers(vec![Arc::new(
        default_parser,
    )]))
}

/// `TikaTest.AUTO_DETECT_PARSER` on the module's class path.
pub fn default_auto_detect_parser() -> Arc<dyn Parser> {
    auto_detect_parser(module_parsers())
}

pub fn test_document(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/test-documents")
        .join(name)
}

pub fn document_stream(name: &str) -> TikaInputStream {
    TikaInputStream::from_path(&test_document(name)).unwrap()
}

/// `XMLResult`.
pub struct XmlResult {
    pub xml: String,
    pub metadata: Metadata,
}

/// `getXML(tis, parser, metadata)`.
pub fn get_xml_from(
    tis: &mut TikaInputStream,
    parser: &dyn Parser,
    mut metadata: Metadata,
) -> Result<XmlResult, TikaError> {
    let mut handler = ToXmlContentHandler::new();
    parser.parse(tis, &mut handler, &mut metadata, &mut ParseContext::new())?;
    Ok(XmlResult {
        xml: ContentHandler::as_string(&handler),
        metadata,
    })
}

/// `getXML(bytes, parser, metadata)`.
pub fn get_xml_bytes(bytes: &[u8], parser: &dyn Parser, metadata: Metadata) -> XmlResult {
    get_xml_from(
        &mut TikaInputStream::from_bytes(bytes.to_vec()),
        parser,
        metadata,
    )
    .unwrap()
}

/// `getXML(fileName)`: through the `AutoDetectParser`, the resource name
/// set.
pub fn get_xml_file(name: &str) -> XmlResult {
    let mut metadata = Metadata::new();
    metadata.set(&tcp::RESOURCE_NAME_KEY, name);
    get_xml_from(
        &mut document_stream(name),
        default_auto_detect_parser().as_ref(),
        metadata,
    )
    .unwrap()
}

/// `new Tika().parseToString(stream, metadata)`: the body text through the
/// `AutoDetectParser`, up to Tika's default write limit.
pub fn parse_to_string(tis: &mut TikaInputStream, metadata: &mut Metadata) -> String {
    let mut handler = BodyContentHandler::default();
    let parser = default_auto_detect_parser();
    // the write limit is not an error for Tika.parseToString
    let _ = parser.parse(tis, &mut handler, metadata, &mut ParseContext::new());
    handler.as_string()
}

/// `parseToString(bytes)`.
pub fn parse_bytes_to_string(bytes: &[u8]) -> String {
    parse_to_string(
        &mut TikaInputStream::from_bytes(bytes.to_vec()),
        &mut Metadata::new(),
    )
}

/// `getRecursiveMetadata(fileName, parser, handlerType)`.
pub fn get_recursive_metadata_with(
    name: &str,
    parser: Arc<dyn Parser>,
    handler_type: HandlerType,
) -> Vec<Metadata> {
    let mut metadata = Metadata::new();
    metadata.set(&tcp::RESOURCE_NAME_KEY, name);
    let wrapper = RecursiveParserWrapper::new(parser);
    let factory = Arc::new(BasicContentHandlerFactory::new(handler_type, -1));
    let mut handler = RecursiveParserWrapperHandler::new(factory);
    wrapper
        .parse(
            &mut document_stream(name),
            &mut handler,
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap();
    handler.get_metadata_list()
}

/// `getRecursiveMetadata(fileName)`: the `AutoDetectParser`, XML content.
pub fn get_recursive_metadata(name: &str) -> Vec<Metadata> {
    get_recursive_metadata_with(name, default_auto_detect_parser(), HandlerType::Xml)
}

/// `TikaTest.assertContains`.
pub fn assert_contains(needle: &str, haystack: &str) {
    assert!(
        haystack.contains(needle),
        "{needle:?} not found in:\n{haystack}"
    );
}

/// `TikaTest.assertNotContained`.
pub fn assert_not_contained(needle: &str, haystack: &str) {
    assert!(
        !haystack.contains(needle),
        "{needle:?} found in:\n{haystack}"
    );
}

/// `String.getBytes(ISO_8859_1)`.
pub fn latin1(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| u8::try_from(c as u32).expect("Latin-1"))
        .collect()
}
