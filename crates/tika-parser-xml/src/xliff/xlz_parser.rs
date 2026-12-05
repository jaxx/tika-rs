// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.xliff.XLZParser`.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::io::{self, Cursor, Read};
use std::rc::Rc;

use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::mime::MediaType;
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{ContentHandler, EndDocumentShieldingContentHandler, XhtmlContentHandler};
use zip::ZipArchive;

use super::Xliff12Parser;
use crate::xml::SharedMetadata;

const XLF: &str = ".xlf";

/// `XLZParser`: a zip of XLIFF 1.2 files; each entry whose name holds
/// `.xlf` is parsed into the one document.
#[derive(Debug, Default, Clone, Copy)]
pub struct XlzParser {
    xliff_parser: Xliff12Parser,
}

impl XlzParser {
    pub fn new() -> Self {
        XlzParser {
            xliff_parser: Xliff12Parser,
        }
    }
}

fn zip_error(e: zip::result::ZipError) -> TikaError {
    TikaError::Io(io::Error::other(e))
}

impl XlzParser {
    fn parse_shared(
        &self,
        tis: &mut TikaInputStream,
        base_handler: &mut dyn ContentHandler,
        metadata: &SharedMetadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        // Java opens a ZipFile (central directory order) when the stream
        // has a file or an open container, else reads a ZipInputStream
        // (local headers); both are read from the central directory here
        let streaming = !tis.has_file();
        let mut data = Vec::new();
        tis.read_to_end(&mut data).map_err(TikaError::Io)?;
        let mut archive = ZipArchive::new(Cursor::new(data)).map_err(zip_error)?;
        if streaming && archive.is_empty() {
            return Err(TikaError::Io(io::Error::other(
                "No entries found in ZipInputStream",
            )));
        }

        let xhtml = XhtmlContentHandler::with_shared_metadata(
            base_handler,
            Rc::clone(metadata),
            Some(context),
        );
        let mut handler = EndDocumentShieldingContentHandler::new(xhtml);
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(zip_error)?;
            if !entry.name().map_err(zip_error)?.contains(XLF) {
                continue;
            }
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).map_err(TikaError::Io)?;
            let mut entry_tis = TikaInputStream::from_bytes(bytes);
            self.xliff_parser
                .parse_shared(&mut entry_tis, &mut handler, metadata, context)?;
        }
        if handler.is_end_document_was_called() {
            handler.really_end_document()?;
        }
        Ok(())
    }
}

impl Parser for XlzParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        [MediaType::new("application", "x-xliff+zip")]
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
        "org.apache.tika.parser.xliff.XLZParser"
    }
}
