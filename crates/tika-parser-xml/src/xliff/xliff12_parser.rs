// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.xliff.XLIFF12Parser`.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, http_headers};
use tika_core::mime::MediaType;
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{ContentHandler, OfflineEntityResolver, XhtmlContentHandler};
use tika_core::utils::xml_reader_utils;

use super::xliff12_content_handler::Xliff12ContentHandler;
use crate::xml::SharedMetadata;

const XLF_CONTENT_TYPE: &str = "application/x-xliff+xml";

/// `XLIFF12Parser`: an XLIFF 1.2 document, one `<div>` per file (its name
/// as `<h1>`) and per translation unit, a `<p lang>` per source and
/// target; languages and counts as metadata.
#[derive(Debug, Default, Clone, Copy)]
pub struct Xliff12Parser;

impl Xliff12Parser {
    /// `parse` over the document's metadata as shared with the caller
    /// (`XLZParser` writes the same object around it).
    pub(crate) fn parse_shared(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &SharedMetadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        metadata
            .borrow_mut()
            .set(&http_headers::CONTENT_TYPE, XLF_CONTENT_TYPE);
        let mut xhtml =
            XhtmlContentHandler::with_shared_metadata(handler, Rc::clone(metadata), Some(context));
        xhtml.start_document()?;
        tis.set_close_shield();
        let parsed = {
            let mut xliff = Xliff12ContentHandler::new(&mut xhtml, Rc::clone(metadata));
            xml_reader_utils::parse_sax_with(
                tis,
                &mut xliff,
                OfflineEntityResolver::new(Some(context)),
            )
        };
        // finally
        tis.remove_close_shield();
        xhtml.end_document()?;
        parsed
    }
}

impl Parser for Xliff12Parser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        [MediaType::new("application", "x-xliff+xml")]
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
        let shared = Rc::new(RefCell::new(std::mem::take(metadata)));
        let result = self.parse_shared(tis, handler, &shared, context);
        *metadata = shared.take();
        result
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.xliff.XLIFF12Parser"
    }
}
