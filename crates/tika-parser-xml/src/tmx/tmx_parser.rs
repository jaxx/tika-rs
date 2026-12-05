// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.tmx.TMXParser`.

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

use super::tmx_content_handler::TmxContentHandler;

const TMX_CONTENT_TYPE: &str = "application/x-tmx";

/// `TMXParser`: a TMX translation memory, one `<div>` per translation
/// unit and one `<p lang>` per variant; header facts and counts as
/// metadata.
#[derive(Debug, Default, Clone, Copy)]
pub struct TmxParser;

impl Parser for TmxParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        [MediaType::new("application", "x-tmx")]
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
        metadata.set(&http_headers::CONTENT_TYPE, TMX_CONTENT_TYPE);
        let shared = Rc::new(RefCell::new(std::mem::take(metadata)));
        let result = (|| {
            let mut xhtml = XhtmlContentHandler::with_shared_metadata(
                handler,
                Rc::clone(&shared),
                Some(context),
            );
            xhtml.start_document()?;
            tis.set_close_shield();
            let parsed = {
                let mut tmx = TmxContentHandler::new(&mut xhtml, Rc::clone(&shared));
                xml_reader_utils::parse_sax_with(
                    tis,
                    &mut tmx,
                    OfflineEntityResolver::new(Some(context)),
                )
            };
            // finally
            tis.remove_close_shield();
            xhtml.end_document()?;
            parsed
        })();
        *metadata = shared.take();
        result
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.tmx.TMXParser"
    }
}
