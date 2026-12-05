// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.xml.DcXMLParser`.

use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::LazyLock;

use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, Property, dublin_core, tika_core_properties as tcp};
use tika_core::mime::MediaType;
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{ContentHandler, TeeContentHandler};

use super::xml_parser::xml_types;
use super::{
    ElementMetadataHandler, SharedMetadata, XmlContentHandlerFactory, XmlParser, parse_xml,
};

/// `DcXMLParser`: [`XmlParser`] that also reads the Dublin Core elements
/// into metadata.
#[derive(Debug, Default, Clone, Copy)]
pub struct DcXmlParser;

/// The Dublin Core elements and their properties, in Java's tee order.
const DUBLIN_CORE: &[(&LazyLock<Property>, &str)] = &[
    (&tcp::TITLE, "title"),
    (&tcp::SUBJECT, "subject"),
    (&tcp::CREATOR, "creator"),
    (&tcp::DESCRIPTION, "description"),
    (&tcp::PUBLISHER, "publisher"),
    (&tcp::CONTRIBUTOR, "contributor"),
    (&tcp::CREATED, "date"),
    (&tcp::TYPE, "type"),
    (&tcp::FORMAT, "format"),
    (&tcp::IDENTIFIER, "identifier"),
    (&tcp::LANGUAGE, "language"),
    (&tcp::SOURCE, "source"),
    (&tcp::RIGHTS, "rights"),
];

impl XmlContentHandlerFactory for DcXmlParser {
    fn content_handler<'a>(
        &self,
        handler: &'a mut dyn ContentHandler,
        metadata: &SharedMetadata,
        context: &'a mut ParseContext,
    ) -> Box<dyn ContentHandler + 'a> {
        let mut handlers = vec![XmlParser.content_handler(handler, metadata, context)];
        for (property, element) in DUBLIN_CORE {
            handlers.push(Box::new(ElementMetadataHandler::with_property(
                dublin_core::NAMESPACE_URI_DC,
                element,
                Rc::clone(metadata),
                Property::clone(property),
            )));
        }
        Box::new(TeeContentHandler::new(handlers))
    }
}

impl Parser for DcXmlParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        xml_types()
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        parse_xml(self, tis, handler, metadata, context)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.xml.DcXMLParser"
    }
}
