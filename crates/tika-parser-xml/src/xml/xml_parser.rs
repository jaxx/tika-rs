// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.xml.XMLParser`.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, http_headers};
use tika_core::mime::MediaType;
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{
    ContentHandler, EmbeddedContentHandler, OfflineEntityResolver, TaggedContentHandler,
    TextContentHandler, XhtmlContentHandler, throw_if_tagged_by,
};
use tika_core::utils::xml_reader_utils;

use super::SharedMetadata;

/// `XMLParser.getContentHandler(handler, metadata, context)`, the hook its
/// subclasses override: the handler the document's SAX events go to.
/// `handler` is the caller's (tagged) handler, inside the `<p>` the parser
/// opened; `metadata` is the document's, shared for the parse.
pub trait XmlContentHandlerFactory {
    fn content_handler<'a>(
        &self,
        handler: &'a mut dyn ContentHandler,
        metadata: &SharedMetadata,
        context: &'a mut ParseContext,
    ) -> Box<dyn ContentHandler + 'a>;
}

/// `XMLParser`: the document's character data, in one `<p>`. Not
/// service-loaded (`spi = false`); [`DcXmlParser`](super::DcXmlParser)
/// handles `application/xml`.
#[derive(Debug, Default, Clone, Copy)]
pub struct XmlParser;

/// `XMLParser`'s supported types: `application/xml` and `image/svg+xml`.
pub(crate) fn xml_types() -> BTreeSet<MediaType> {
    [
        MediaType::new("application", "xml"),
        MediaType::new("image", "svg+xml"),
    ]
    .into_iter()
    .collect()
}

impl XmlContentHandlerFactory for XmlParser {
    /// `new TextContentHandler(handler, true)`.
    fn content_handler<'a>(
        &self,
        handler: &'a mut dyn ContentHandler,
        _metadata: &SharedMetadata,
        _context: &'a mut ParseContext,
    ) -> Box<dyn ContentHandler + 'a> {
        Box::new(TextContentHandler::with_spaces(handler, true))
    }
}

impl Parser for XmlParser {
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
        "org.apache.tika.parser.xml.XMLParser"
    }
}

/// `XMLParser.parse` with `factory` as its `getContentHandler`.
pub fn parse_xml(
    factory: &dyn XmlContentHandlerFactory,
    tis: &mut TikaInputStream,
    handler: &mut dyn ContentHandler,
    metadata: &mut Metadata,
    context: &mut ParseContext,
) -> Result<(), TikaError> {
    if metadata.get(&*http_headers::CONTENT_TYPE).is_none() {
        metadata.set(&http_headers::CONTENT_TYPE, "application/xml");
    }
    let shared = Rc::new(RefCell::new(std::mem::take(metadata)));
    let result = parse_shared(factory, tis, handler, &shared, context);
    *metadata = shared.take();
    result
}

fn parse_shared(
    factory: &dyn XmlContentHandlerFactory,
    tis: &mut TikaInputStream,
    handler: &mut dyn ContentHandler,
    metadata: &SharedMetadata,
    context: &mut ParseContext,
) -> Result<(), TikaError> {
    let mut xhtml = XhtmlContentHandler::with_shared_metadata(
        &mut *handler,
        Rc::clone(metadata),
        Some(context),
    );
    xhtml.start_document()?;
    xhtml.start_element_named("p")?;
    // made before the content handler takes the context
    let resolver = OfflineEntityResolver::new(Some(context));
    tis.set_close_shield();
    let result = {
        // Java tags the caller's handler itself, not the XHTML wrapper:
        // the text goes past the XHTML handler, into its <p>
        let raw = xhtml
            .delegate()
            .and_then(ContentHandler::delegate)
            .expect("XhtmlContentHandler wraps the handler in a SafeContentHandler");
        let mut tagged = TaggedContentHandler::new(raw);
        let tag = tagged.tag();
        let parsed = {
            let inner = factory.content_handler(&mut tagged, metadata, context);
            let mut embedded = EmbeddedContentHandler::new(inner);
            xml_reader_utils::parse_sax_with(tis, &mut embedded, resolver)
        };
        match parsed {
            Err(e) if e.is_sax_exception() => match throw_if_tagged_by(e, tag) {
                Err(downstream) => Err(downstream),
                Ok(e) => Err(TikaError::tika("XML parse error").with_source(e)),
            },
            other => other,
        }
    };
    // finally: an error here replaces the parse's
    tis.remove_close_shield();
    xhtml.end_element_named("p")?;
    xhtml.end_document()?;
    result
}
