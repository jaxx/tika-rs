// SPDX-License-Identifier: Apache-2.0

//! Port of `DcXMLParserTest`.

mod common;

use common::*;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties as tcp};
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::DefaultHandler;
use tika_parser_xml::DcXmlParser;

// Java: DcXMLParserTest#testXMLParserAsciiChars
#[test]
fn test_xml_parser_ascii_chars() {
    let (content, metadata) = parse_body(&DcXmlParser, "testXML.xml");
    assert_eq!(
        Some("application/xml"),
        metadata.get(&*http_headers::CONTENT_TYPE)
    );
    assert_eq!(Some("Tika test document"), metadata.get(&*tcp::TITLE));
    assert_eq!(Some("Rida Benjelloun"), metadata.get(&*tcp::CREATOR));
    // the file's 5 dc:subject tags, a multi-valued entry in file order
    assert!(metadata.is_multi_valued(&*tcp::SUBJECT));
    assert_eq!(
        ["Java", "XML", "XSLT", "JDOM", "Indexation"].as_slice(),
        metadata.get_values(&*tcp::SUBJECT)
    );
    assert_eq!(
        Some("Framework d'indexation des documents XML, HTML, PDF etc.."),
        metadata.get(&*tcp::DESCRIPTION)
    );
    assert_eq!(
        Some("http://www.apache.org"),
        metadata.get(&*tcp::IDENTIFIER)
    );
    assert_eq!(Some("test"), metadata.get(&*tcp::TYPE));
    assert_eq!(Some("application/msword"), metadata.get(&*tcp::FORMAT));
    assert_eq!(Some("Fr"), metadata.get(&*tcp::LANGUAGE));
    assert!(
        metadata
            .get(&*tcp::RIGHTS)
            .unwrap()
            .contains("testing chars")
    );
    assert_contains("Tika test document", &content);
    assert_eq!(
        Some("2000-12-01T00:00:00.000Z"),
        metadata.get(&*tcp::CREATED)
    );
}

// Java: DcXMLParserTest#testXMLParserNonAsciiChars
#[test]
fn test_xml_parser_non_ascii_chars() {
    let mut metadata = Metadata::new();
    DcXmlParser
        .parse(
            &mut stream("testXML.xml"),
            &mut DefaultHandler,
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap();
    assert_eq!(
        Some("Archim\u{E8}de et Lius \u{E0} Ch\u{E2}teauneuf testing chars en \u{E9}t\u{E9}"),
        metadata.get(&*tcp::RIGHTS)
    );
}

// Java: DcXMLParserTest#testNoSpaces (TIKA-1048)
#[test]
fn test_no_spaces() {
    let text = get_xml("testXML2.xml");
    assert!(!text.contains("testSubject"));
}
