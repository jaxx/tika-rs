// SPDX-License-Identifier: Apache-2.0

//! Port of `TextAndAttributeXMLParserTest`.

mod common;

use common::*;
use tika_core::metadata::http_headers;
use tika_parser_xml::TextAndAttributeXmlParser;

// Java: TextAndAttributeXMLParserTest#testParseTextAndAttributes
#[test]
fn test_parse_text_and_attributes() {
    let (output, metadata) = parse_body(&TextAndAttributeXmlParser, "testXML2.xml");
    assert_eq!(
        Some("application/xml"),
        metadata.get(&*http_headers::CONTENT_TYPE)
    );
    assert!(
        output.contains("document type Microsoft Word 2003/2004"),
        "{output}"
    );
    assert!(
        output.contains("doc_property type title Title test"),
        "{output}"
    );
    assert!(
        output.contains("doc_property type subject Subject test"),
        "{output}"
    );
}
