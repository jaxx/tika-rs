// SPDX-License-Identifier: Apache-2.0

//! Port of `EmptyAndDuplicateElementsXMLParserTest`.

mod common;

use std::rc::Rc;
use std::sync::LazyLock;

use common::*;
use tika_core::metadata::Property;
use tika_core::parser::ParseContext;
use tika_core::sax::{ContentHandler, TeeContentHandler};
use tika_parser_xml::{
    ElementMetadataHandler, SharedMetadata, XmlContentHandlerFactory, XmlParser,
};

static FIRST_NAME: LazyLock<Property> =
    LazyLock::new(|| Property::internal_text_bag("custom:FirstName"));
static LAST_NAME: LazyLock<Property> =
    LazyLock::new(|| Property::internal_text_bag("custom:LastName"));

/// `DefaultCustomXMLTestParser` (and, with `allow`, its
/// `AllowEmptiesAndDuplicatesCustomXMLTestParser` subclass).
struct CustomXmlTestParser {
    allow_empties_and_duplicates: bool,
}

impl CustomXmlTestParser {
    fn custom_element_handler(
        &self,
        metadata: &SharedMetadata,
        property: &Property,
        local_part: &str,
    ) -> ElementMetadataHandler {
        ElementMetadataHandler::with_property_flags(
            "http://custom",
            local_part,
            Rc::clone(metadata),
            property.clone(),
            self.allow_empties_and_duplicates,
            self.allow_empties_and_duplicates,
        )
    }
}

impl XmlContentHandlerFactory for CustomXmlTestParser {
    fn content_handler<'a>(
        &self,
        handler: &'a mut dyn ContentHandler,
        metadata: &SharedMetadata,
        context: &'a mut ParseContext,
    ) -> Box<dyn ContentHandler + 'a> {
        Box::new(TeeContentHandler::new(vec![
            XmlParser.content_handler(handler, metadata, context),
            Box::new(self.custom_element_handler(metadata, &FIRST_NAME, "FirstName")),
            Box::new(self.custom_element_handler(metadata, &LAST_NAME, "LastName")),
        ]))
    }
}

fn parse(allow_empties_and_duplicates: bool) -> tika_core::metadata::Metadata {
    let mut metadata = tika_core::metadata::Metadata::new();
    let mut handler = tika_core::sax::BodyContentHandler::default();
    tika_parser_xml::xml::parse_xml(
        &CustomXmlTestParser {
            allow_empties_and_duplicates,
        },
        &mut stream("testXML3.xml"),
        &mut handler,
        &mut metadata,
        &mut ParseContext::new(),
    )
    .unwrap();
    metadata
}

// Java: EmptyAndDuplicateElementsXMLParserTest#testDefaultBehavior
#[test]
fn test_default_behavior() {
    let metadata = parse(false);
    assert_eq!(4, metadata.get_values(&*FIRST_NAME).len());
    assert_eq!(2, metadata.get_values(&*LAST_NAME).len());
    assert_eq!("John", metadata.get_values(&*FIRST_NAME)[0]);
    assert_eq!("Smith", metadata.get_values(&*LAST_NAME)[0]);
    assert_eq!("Jane", metadata.get_values(&*FIRST_NAME)[1]);
    assert_eq!("Doe", metadata.get_values(&*LAST_NAME)[1]);
    // Bob's last name was empty: no entry for it
    assert_eq!("Bob", metadata.get_values(&*FIRST_NAME)[2]);
    // Kate's was a duplicate
    assert_eq!("Kate", metadata.get_values(&*FIRST_NAME)[3]);
}

// Java: EmptyAndDuplicateElementsXMLParserTest#testEmptiesAndRepeats
#[test]
fn test_empties_and_repeats() {
    let metadata = parse(true);
    assert_eq!(4, metadata.get_values(&*FIRST_NAME).len());
    assert_eq!(4, metadata.get_values(&*LAST_NAME).len());
    assert_eq!("John", metadata.get_values(&*FIRST_NAME)[0]);
    assert_eq!("Smith", metadata.get_values(&*LAST_NAME)[0]);
    assert_eq!("Jane", metadata.get_values(&*FIRST_NAME)[1]);
    assert_eq!("Doe", metadata.get_values(&*LAST_NAME)[1]);
    assert_eq!("Bob", metadata.get_values(&*FIRST_NAME)[2]);
    assert_eq!("", metadata.get_values(&*LAST_NAME)[2]);
    assert_eq!("Kate", metadata.get_values(&*FIRST_NAME)[3]);
    assert_eq!("Smith", metadata.get_values(&*LAST_NAME)[3]);
}
