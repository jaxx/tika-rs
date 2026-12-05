// SPDX-License-Identifier: Apache-2.0

//! Port of `TMXParserTest`.

mod common;

use common::*;
use tika_parser_xml::TmxParser;

// Java: TMXParserTest#testTMX
#[test]
fn test_tmx() {
    let (content, metadata) = parse_body(&TmxParser, "testTMX.tmx");
    assert_contains("Hello world!", &content);
    assert_contains("Salut lume!", &content);
    assert_eq!(Some("1"), metadata.get("tu-count"));
    assert_eq!(Some("2"), metadata.get("tuv-count"));
    assert_eq!(Some("en-us"), metadata.get("source-language"));
    assert_eq!(Some("ro-ro"), metadata.get("target-language"));
    assert_eq!(Some("apache-tika"), metadata.get("creation-tool"));
}

// Java: TMXParserTest#testTMXToXMLHandler
#[test]
fn test_tmx_to_xml_handler() {
    let xml = get_xml("testTMX.tmx");
    assert_contains("<p lang=\"en-us\">Hello world!</p>", &xml);
    assert_contains("<p lang=\"ro-ro\">Salut lume!</p>", &xml);
}
