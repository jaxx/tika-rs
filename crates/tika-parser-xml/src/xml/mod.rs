// SPDX-License-Identifier: Apache-2.0

//! Ports of `org.apache.tika.parser.xml`.

use std::cell::RefCell;
use std::rc::Rc;

use tika_core::metadata::Metadata;

mod abstract_metadata_handler;
mod attribute_dependant_metadata_handler;
mod attribute_metadata_handler;
mod dc_xml_parser;
mod element_metadata_handler;
mod fiction_book_parser;
mod metadata_handler;
mod text_and_attribute_xml_parser;
mod xml_parser;
mod xml_profiler;

pub(crate) use abstract_metadata_handler::AbstractMetadataHandler;
pub use attribute_dependant_metadata_handler::AttributeDependantMetadataHandler;
pub use attribute_metadata_handler::AttributeMetadataHandler;
pub use dc_xml_parser::DcXmlParser;
pub use element_metadata_handler::ElementMetadataHandler;
pub use fiction_book_parser::FictionBookParser;
#[allow(deprecated)]
pub use metadata_handler::MetadataHandler;
pub use text_and_attribute_xml_parser::TextAndAttributeXmlParser;
pub use xml_parser::{XmlContentHandlerFactory, XmlParser, parse_xml};
pub use xml_profiler::{ENTITY_LOCAL_NAMES, ENTITY_URIS, ROOT_ENTITY, XmlProfiler};

/// The document's `Metadata` while a parse runs: Java's handlers and the
/// parser share the one object, and write it as they go.
pub type SharedMetadata = Rc<RefCell<Metadata>>;
