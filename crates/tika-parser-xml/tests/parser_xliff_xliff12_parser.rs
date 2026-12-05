// SPDX-License-Identifier: Apache-2.0

//! Port of `XLIFF12ParserTest`.

mod common;

use common::*;
use tika_parser_xml::Xliff12Parser;

// Java: XLIFF12ParserTest#testXLIFF12
#[test]
fn test_xliff12() {
    let (content, metadata) = parse_body(&Xliff12Parser, "testXLIFF12.xlf");
    assert_contains("Hooray", &content);
    assert_eq!(Some("2"), metadata.get("file-count"));
    assert_eq!(Some("4"), metadata.get("tu-count"));
    assert_eq!(Some("en"), metadata.get("source-language"));
    assert_eq!(Some("fr"), metadata.get("target-language"));
}

// Java: XLIFF12ParserTest#testXLIFF12ToXMLHandler
#[test]
fn test_xliff12_to_xml_handler() {
    let xml = get_xml("testXLIFF12.xlf");
    assert_contains("<p lang=\"en\">Another trans-unit</p>", &xml);
    assert_contains("<p lang=\"fr\">Un autre trans-unit</p>", &xml);
}
