// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.xml.TextAndAttributeXMLParser`.

use std::collections::BTreeSet;

use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::mime::MediaType;
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{ContentHandler, TextAndAttributeContentHandler};

use super::xml_parser::xml_types;
use super::{SharedMetadata, XmlContentHandlerFactory, parse_xml};

/// `TextAndAttributeXMLParser`: [`XmlParser`](super::XmlParser) that
/// also writes each element's attributes as text. Not a service-loaded
/// component in Java.
#[derive(Debug, Default, Clone, Copy)]
pub struct TextAndAttributeXmlParser;

impl XmlContentHandlerFactory for TextAndAttributeXmlParser {
    /// `new TextAndAttributeContentHandler(handler, true)`.
    fn content_handler<'a>(
        &self,
        handler: &'a mut dyn ContentHandler,
        _metadata: &SharedMetadata,
        _context: &'a mut ParseContext,
    ) -> Box<dyn ContentHandler + 'a> {
        Box::new(TextAndAttributeContentHandler::with_spaces(handler, true))
    }
}

impl Parser for TextAndAttributeXmlParser {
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
        "org.apache.tika.parser.xml.TextAndAttributeXMLParser"
    }
}
