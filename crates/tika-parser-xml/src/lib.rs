// SPDX-License-Identifier: Apache-2.0

//! Port of Tika's `tika-parser-xml-module`: the generic [`XmlParser`] and
//! its Dublin Core, FictionBook and text-and-attribute variants, the
//! metadata handlers they are built from, [`XmlProfiler`], and the TMX and
//! XLIFF 1.2 translation formats.
//!
//! The SAX parser is tika-core's port of the JDK's Xerces
//! ([`tika_core::utils::xml_reader_utils`]); see the crate README.

use std::sync::Arc;

use tika_core::parser::Parser;

pub mod tmx;
pub mod xliff;
pub mod xml;

pub use tmx::TmxParser;
pub use xliff::{Xliff12Parser, XlzParser};
#[allow(deprecated)]
pub use xml::MetadataHandler;
pub use xml::{
    AttributeDependantMetadataHandler, AttributeMetadataHandler, DcXmlParser,
    ElementMetadataHandler, FictionBookParser, SharedMetadata, TextAndAttributeXmlParser,
    XmlContentHandlerFactory, XmlParser, XmlProfiler,
};

/// The module's service-loaded parsers (`@TikaComponent`; `XMLParser` and
/// `XMLProfiler` are `spi = false`, `TextAndAttributeXMLParser` is not a
/// component).
pub fn parsers() -> Vec<Arc<dyn Parser>> {
    vec![
        Arc::new(TmxParser),
        Arc::new(Xliff12Parser),
        Arc::new(XlzParser::new()),
        Arc::new(DcXmlParser),
        Arc::new(FictionBookParser),
    ]
}
