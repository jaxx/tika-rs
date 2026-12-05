// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.xml.XMLProfiler`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, Property};
use tika_core::mime::MediaType;
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{Attributes, ContentHandler, SaxResult};
use tika_core::utils::xml_reader_utils;

/// `XMLProfiler.ROOT_ENTITY`: the root element's qualified name.
pub static ROOT_ENTITY: LazyLock<Property> =
    LazyLock::new(|| Property::internal_text("xmlprofiler:root-entity"));
/// `XMLProfiler.ENTITY_URIS`: the element namespaces, sorted.
pub static ENTITY_URIS: LazyLock<Property> =
    LazyLock::new(|| Property::internal_text_bag("xmlprofiler:entity-uris"));
/// `XMLProfiler.ENTITY_LOCAL_NAMES`: per namespace (as in
/// [`ENTITY_URIS`]), its element local names, sorted and space-joined.
pub static ENTITY_LOCAL_NAMES: LazyLock<Property> =
    LazyLock::new(|| Property::internal_text_bag("xmlprofiler:entity-local-names"));

/// `XMLProfiler`: no content, only which elements a document uses. Not
/// service-loaded (`spi = false`).
#[derive(Debug, Default, Clone, Copy)]
pub struct XmlProfiler;

impl Parser for XmlProfiler {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        [
            MediaType::new("application", "xml"),
            // XMP ("If a MIME type is needed, use application/rdf+xml.")
            MediaType::new("application", "rdf+xml"),
            // XFA
            MediaType::new("application", "vnd.adobe.xdp+xml"),
        ]
        .into_iter()
        .collect()
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        _handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        tis.set_close_shield();
        let mut profile = XmlProfileHandler {
            metadata,
            starts: 0,
            entities: BTreeMap::new(),
        };
        let result = xml_reader_utils::parse_sax(tis, &mut profile, Some(context));
        tis.remove_close_shield();
        result
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.xml.XMLProfiler"
    }
}

/// `XMLProfileHandler`.
struct XmlProfileHandler<'m> {
    metadata: &'m mut Metadata,
    starts: usize,
    /// Namespace URI to local names (Java's `TreeMap` of `TreeSet`s).
    entities: BTreeMap<String, BTreeSet<String>>,
}

impl ContentHandler for XmlProfileHandler<'_> {
    fn start_element(
        &mut self,
        uri: &str,
        local_name: &str,
        q_name: &str,
        _atts: &Attributes,
    ) -> SaxResult {
        if self.starts == 0 {
            self.metadata.set(&ROOT_ENTITY, q_name);
        }
        self.entities
            .entry(uri.to_string())
            .or_default()
            .insert(local_name.to_string());
        self.starts += 1;
        Ok(())
    }

    fn end_document(&mut self) -> SaxResult {
        let uris: Vec<&str> = self.entities.keys().map(String::as_str).collect();
        let local_names: Vec<String> = self
            .entities
            .values()
            .map(|names| {
                names
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        self.metadata.set_values(&ENTITY_URIS, &uris);
        self.metadata.set_values(&ENTITY_LOCAL_NAMES, &local_names);
        Ok(())
    }
}
