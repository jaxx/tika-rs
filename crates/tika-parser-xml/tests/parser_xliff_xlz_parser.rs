// SPDX-License-Identifier: Apache-2.0

//! Port of `XLZParserTest`.

mod common;

use common::*;
use tika_parser_xml::XlzParser;

// Java: XLZParserTest#testXLZ
#[test]
fn test_xlz() {
    let (content, metadata) = parse_body(&XlzParser::new(), "testXLIFF12.xlz");
    assert_contains("Hooray", &content);
    assert_eq!(Some("2"), metadata.get("file-count"));
    assert_eq!(Some("4"), metadata.get("tu-count"));
    assert_eq!(Some("en"), metadata.get("source-language"));
    assert_eq!(Some("fr"), metadata.get("target-language"));
}
