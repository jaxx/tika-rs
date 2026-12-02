// SPDX-License-Identifier: Apache-2.0

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tika_core::detect::{DefaultEncodingDetector, EncodingDetector, tika_core_encoding_detectors};
use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::parser::{AutoDetectParser, DefaultParser, ParseContext, Parser};
use tika_core::sax::ToXmlContentHandler;

/// The `DefaultEncodingDetector` Java's `new TXTParser()` builds on the
/// module's test class path: tika-app's chain.
pub fn encoding_detector() -> Arc<dyn EncodingDetector> {
    let mut detectors = tika_encoding_detector_html::encoding_detectors();
    detectors.extend(tika_encoding_detector_mojibuster::encoding_detectors());
    detectors.extend(tika_ml_junkdetect::encoding_detectors());
    detectors.extend(tika_core_encoding_detectors());
    Arc::new(DefaultEncodingDetector::with_detectors(detectors, &[]))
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
    auto_detect_parser(tika_parser_text::parsers())
}

pub fn test_document(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/test-documents")
        .join(name)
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
        xml: tika_core::sax::ContentHandler::as_string(&handler),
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

/// `getXML(fileName, parser)`: the resource name set.
pub fn get_xml_file(name: &str, parser: &dyn Parser) -> XmlResult {
    let mut metadata = Metadata::new();
    metadata.set(
        &tika_core::metadata::tika_core_properties::RESOURCE_NAME_KEY,
        name,
    );
    let mut tis = TikaInputStream::from_path(&test_document(name)).unwrap();
    get_xml_from(&mut tis, parser, metadata).unwrap()
}

/// `TikaTest.assertContains`.
pub fn assert_contains(needle: &str, haystack: &str) {
    assert!(
        haystack.contains(needle),
        "{needle:?} not found in:\n{haystack}"
    );
}

/// `String.getBytes(charset)` for the few charsets the tests use.
pub fn utf16le(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

pub fn latin1(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| u8::try_from(c as u32).expect("Latin-1"))
        .collect()
}
