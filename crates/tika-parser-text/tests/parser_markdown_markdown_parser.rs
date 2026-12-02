// SPDX-License-Identifier: Apache-2.0

//! Port of `MarkdownParserTest`.

mod common;

use std::sync::Arc;

use common::*;
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties as tcp};
use tika_core::parser::{ParseContext, Parser, RecursiveParserWrapper};
use tika_core::sax::{
    BasicContentHandlerFactory, ContentHandler, HandlerType, RecursiveParserWrapperHandler,
    ToMarkdownContentHandler,
};

/// `parseString(markdown)`: through the `AutoDetectParser`, named `test.md`.
fn parse_string(markdown: &str) -> XmlResult {
    let mut metadata = Metadata::new();
    metadata.set(&tcp::RESOURCE_NAME_KEY, "test.md");
    get_xml_bytes(
        markdown.as_bytes(),
        default_auto_detect_parser().as_ref(),
        metadata,
    )
}

// Java: MarkdownParserTest#testBasic
#[test]
fn test_basic() {
    let r = get_xml_file("testMARKDOWN.md", default_auto_detect_parser().as_ref());
    let xhtml = &r.xml;
    for s in [
        "<h1>Title</h1>",
        "<strong>bold</strong>",
        "<em>italic</em>",
        "<del>struck</del>",
        "<code>inline</code>",
        "<li>one</li>",
        "<ol start=\"3\">",
        "<blockquote>",
        "href=\"https://example.com\"",
        // the full fence info next to the language class
        "class=\"language-java\"",
        "data-info=\"java title=&quot;Example&quot;\"",
        // a GFM table with alignments
        "<thead>",
        "<th align=\"left\">L</th>",
        "<th align=\"center\">C</th>",
        "<td align=\"right\">c</td>",
        // alt text keeps code spans
        "alt=\"see config.json for details\"",
        "title=\"Tika\"",
    ] {
        assert_contains(s, xhtml);
    }
    let content_type = r.metadata.get(&*http_headers::CONTENT_TYPE).unwrap();
    assert!(
        content_type.starts_with("text/markdown; charset="),
        "{content_type}"
    );
    assert_contains("Café naïve résumé", xhtml);
}

// Java: MarkdownParserTest#testRawHtmlIsEscaped
#[test]
fn test_raw_html_is_escaped() {
    let xhtml = parse_string("before\n\n<script>alert(1)</script>\n\nand inline <b>bold</b>\n").xml;
    assert!(!xhtml.contains("<script>"), "{xhtml}");
    assert_contains("&lt;script&gt;alert(1)&lt;/script&gt;", &xhtml);
    assert!(!xhtml.contains("<b>"), "{xhtml}");
    assert_contains("&lt;b&gt;bold&lt;/b&gt;", &xhtml);
}

// Java: MarkdownParserTest#testOrderedListStartsAtOneNeedsNoAttribute
#[test]
fn test_ordered_list_starts_at_one_needs_no_attribute() {
    assert!(!parse_string("1. a\n2. b\n").xml.contains("start="));
}

// Java: MarkdownParserTest#testLineBreaks
#[test]
fn test_line_breaks() {
    assert_contains("<br", &parse_string("hard  \nbreak\n").xml);
}

// Java: MarkdownParserTest#testDataURIsBecomeEmbeddedDocuments
#[test]
fn test_data_uris_become_embedded_documents() {
    let mut metadata = Metadata::new();
    metadata.set(&tcp::RESOURCE_NAME_KEY, "testMARKDOWN_dataURI.md");
    let mut tis = TikaInputStream::from_path(&test_document("testMARKDOWN_dataURI.md")).unwrap();
    let wrapper = RecursiveParserWrapper::new(default_auto_detect_parser());
    let factory = Arc::new(BasicContentHandlerFactory::new(HandlerType::Xml, -1));
    let mut handler = RecursiveParserWrapperHandler::new(factory);
    wrapper
        .parse(
            &mut tis,
            &mut handler,
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap();
    let list = handler.get_metadata_list();
    // the container, the image destination, the URI in the raw html block
    assert_eq!(3, list.len());
    assert_eq!(Some("image/gif"), list[1].get(&*http_headers::CONTENT_TYPE));
    assert_eq!(Some("image/gif"), list[2].get(&*http_headers::CONTENT_TYPE));
    assert_eq!(Some("INLINE"), list[1].get(&*tcp::EMBEDDED_RESOURCE_TYPE));
}

// Java: MarkdownParserTest#testDeeplyNestedBlocksAreFlattenedNotFailed
#[test]
fn test_deeply_nested_blocks_are_flattened_not_failed() {
    assert_contains("deep", &parse_string(&("> ".repeat(5000) + "deep\n")).xml);
}

// Java: MarkdownParserTest#testRoundTripsBackToMarkdown
#[test]
fn test_round_trips_back_to_markdown() {
    let markdown = "# Title\n\nSome **bold** and *italic* and ~~struck~~ `inline`.\n";
    let mut metadata = Metadata::new();
    metadata.set(&tcp::RESOURCE_NAME_KEY, "test.md");
    let mut handler = ToMarkdownContentHandler::new();
    default_auto_detect_parser()
        .parse(
            &mut TikaInputStream::from_bytes(markdown.as_bytes().to_vec()),
            &mut handler,
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap();
    let md = handler.as_string();
    for s in ["# Title", "**bold**", "*italic*", "~~struck~~", "`inline`"] {
        assert_contains(s, &md);
    }
}
