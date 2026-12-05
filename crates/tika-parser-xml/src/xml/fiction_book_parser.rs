// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.xml.FictionBookParser`.

use std::collections::BTreeSet;
use std::sync::Arc;

use tika_core::error::TikaError;
use tika_core::extractor::{EmbeddedDocumentExtractor, embedded_document_util};
use tika_core::io::TikaInputStream;
use tika_core::metadata::tika_core_properties::{self as tcp, EmbeddedResourceType};
use tika_core::metadata::{Metadata, http_headers};
use tika_core::mime::MediaType;
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{Attributes, ContentHandler, SaxResult};
use tika_parser_datauri_commons::base64_decode;

use super::{SharedMetadata, XmlContentHandlerFactory, parse_xml};

/// `FictionBookParser`: FictionBook 2 (`.fb2`) text, with its base64
/// `<binary>` images passed to the embedded document extractor (the cover
/// page's as a thumbnail).
#[derive(Debug, Default, Clone, Copy)]
pub struct FictionBookParser;

impl XmlContentHandlerFactory for FictionBookParser {
    fn content_handler<'a>(
        &self,
        handler: &'a mut dyn ContentHandler,
        _metadata: &SharedMetadata,
        context: &'a mut ParseContext,
    ) -> Box<dyn ContentHandler + 'a> {
        Box::new(BinaryElementsDataHandler {
            part_extractor: embedded_document_util::get_embedded_document_extractor(context),
            handler,
            context,
            binary_data: String::new(),
            binary_mode: false,
            in_coverpage: false,
            cover_id: None,
            metadata: None,
        })
    }
}

impl Parser for FictionBookParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        [MediaType::new("application", "x-fictionbook+xml")]
            .into_iter()
            .collect()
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
        "org.apache.tika.parser.xml.FictionBookParser"
    }
}

const ELEMENT_BINARY: &str = "binary";
const ATTRIBUTE_ID: &str = "id";
const ATTRIBUTE_CONTENT_TYPE: &str = "content-type";
const ELEMENT_COVERPAGE: &str = "coverpage";
const ELEMENT_IMAGE: &str = "image";
const XLINK_NS: &str = "http://www.w3.org/1999/xlink";
const ATTRIBUTE_HREF: &str = "href";

/// `BinaryElementsDataHandler`: character data goes to the handler as is
/// (no element events), except a `<binary>`'s, which is collected and
/// parsed as an embedded document.
struct BinaryElementsDataHandler<'a> {
    part_extractor: Arc<dyn EmbeddedDocumentExtractor>,
    handler: &'a mut dyn ContentHandler,
    context: &'a mut ParseContext,
    binary_data: String,
    binary_mode: bool,
    in_coverpage: bool,
    cover_id: Option<String>,
    metadata: Option<Metadata>,
}

impl ContentHandler for BinaryElementsDataHandler<'_> {
    fn start_element(
        &mut self,
        _uri: &str,
        local_name: &str,
        _q_name: &str,
        atts: &Attributes,
    ) -> SaxResult {
        if local_name == ELEMENT_COVERPAGE {
            self.in_coverpage = true;
        } else if self.in_coverpage
            && self.cover_id.is_none()
            && local_name == ELEMENT_IMAGE
            && let Some(id) = atts
                .get_value_ns(XLINK_NS, ATTRIBUTE_HREF)
                .and_then(|href| href.strip_prefix('#'))
        {
            self.cover_id = Some(id.to_string());
        }
        self.binary_mode = local_name == ELEMENT_BINARY;
        if self.binary_mode {
            self.binary_data.clear();
            let mut metadata = Metadata::new_instance(Some(&*self.context));
            let id = atts.get_value_by_q_name(ATTRIBUTE_ID);
            metadata.set(&tcp::RESOURCE_NAME_KEY, id);
            metadata.set(
                &http_headers::CONTENT_TYPE,
                atts.get_value_by_q_name(ATTRIBUTE_CONTENT_TYPE),
            );
            if id.is_some() && id == self.cover_id.as_deref() {
                metadata.set(
                    &tcp::EMBEDDED_RESOURCE_TYPE,
                    EmbeddedResourceType::Thumbnail.to_string().as_str(),
                );
            }
            self.metadata = Some(metadata);
        }
        Ok(())
    }

    fn end_element(&mut self, _uri: &str, local_name: &str, _q_name: &str) -> SaxResult {
        if local_name == ELEMENT_COVERPAGE {
            self.in_coverpage = false;
        }
        if self.binary_mode {
            let mut tis = TikaInputStream::from_bytes(base64_decode(&self.binary_data));
            // Java reuses the metadata object of the last <binary> start
            let metadata = self.metadata.get_or_insert_with(Metadata::new);
            self.part_extractor
                .parse_embedded(&mut tis, &mut *self.handler, metadata, self.context, true)
                .map_err(|e| match e {
                    TikaError::Io(io) => {
                        TikaError::sax("IOException in parseEmbedded").with_source(io)
                    }
                    other => other,
                })?;
            self.binary_mode = false;
            self.binary_data.clear();
        }
        Ok(())
    }

    fn characters(&mut self, ch: &str) -> SaxResult {
        if self.binary_mode {
            self.binary_data.push_str(ch);
            Ok(())
        } else {
            self.handler.characters(ch)
        }
    }

    fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
        self.handler.ignorable_whitespace(ch)
    }
}
