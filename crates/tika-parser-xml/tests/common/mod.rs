// SPDX-License-Identifier: Apache-2.0

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, tika_core_properties as tcp};
use tika_core::parser::{AutoDetectParser, DefaultParser, ParseContext, Parser};
use tika_core::sax::{BodyContentHandler, ContentHandler, ToXmlContentHandler};

pub fn test_document(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/test-documents")
        .join(name)
}

/// `getResourceAsStream("/test-documents/" + name)`.
pub fn stream(name: &str) -> TikaInputStream {
    TikaInputStream::from_path(&test_document(name)).unwrap()
}

/// `TikaTest.AUTO_DETECT_PARSER` on the module's class path.
pub fn auto_detect_parser() -> Arc<dyn Parser> {
    let default_parser =
        DefaultParser::with_encoding_detector(None, tika_parser_xml::parsers(), None, &[]);
    Arc::new(AutoDetectParser::with_parsers(vec![Arc::new(
        default_parser,
    )]))
}

/// `parser.parse(stream(name), new BodyContentHandler(), metadata, new
/// ParseContext())`: the body text and the metadata.
pub fn parse_body(parser: &dyn Parser, name: &str) -> (String, Metadata) {
    let mut metadata = Metadata::new();
    let mut handler = BodyContentHandler::default();
    parser
        .parse(
            &mut stream(name),
            &mut handler,
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap();
    (handler.as_string(), metadata)
}

/// `getXML(name)`: the auto-detect parser's XHTML, the resource name set.
pub fn get_xml(name: &str) -> String {
    let mut metadata = Metadata::new();
    metadata.set(&tcp::RESOURCE_NAME_KEY, name);
    let mut handler = ToXmlContentHandler::new();
    auto_detect_parser()
        .parse(
            &mut stream(name),
            &mut handler,
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap();
    handler.as_string()
}

/// `TikaTest.assertContains`.
pub fn assert_contains(needle: &str, haystack: &str) {
    assert!(
        haystack.contains(needle),
        "{needle:?} not found in:\n{haystack}"
    );
}
