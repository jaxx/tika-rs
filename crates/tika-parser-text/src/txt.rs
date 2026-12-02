// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.txt.TXTParser`.

use std::collections::BTreeSet;
use std::sync::Arc;

use tika_core::detect::{AutoDetectReader, EncodingDetector};
use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::mime::{MediaType, TEXT_PLAIN};
use tika_core::parser::{AbstractEncodingDetectorParser, ParseContext, Parser};
use tika_core::sax::{ContentHandler, XhtmlContentHandler};

use crate::csv::text_and_csv_parser::{set_text_content_type, write_text};

/// `TXTParser`: plain text in the charset the encoding detector finds (the
/// stream's BOM, the metadata's charset, the statistical detectors), as
/// one `<p>`. `Content-Type` keeps an incoming `text/plain` subtype.
///
/// Java marks it `@TikaComponent(spi = false)`: tika-app does not load it
/// ([`TextAndCSVParser`](crate::TextAndCSVParser) handles `text/plain`);
/// it is for direct use.
#[derive(Debug, Clone, Default)]
pub struct TXTParser {
    encoding_detector: AbstractEncodingDetectorParser,
}

impl TXTParser {
    /// `new TXTParser()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `new TXTParser(encodingDetector)`.
    pub fn with_encoding_detector(encoding_detector: Arc<dyn EncodingDetector>) -> Self {
        TXTParser {
            encoding_detector: AbstractEncodingDetectorParser::with_encoding_detector(
                encoding_detector,
            ),
        }
    }
}

impl Parser for TXTParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        [TEXT_PLAIN.clone()].into_iter().collect()
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let detector = self.encoding_detector.get_encoding_detector_for(context);
        let mut reader = AutoDetectReader::new(tis, metadata, detector.as_ref())?;
        set_text_content_type(metadata, reader.get_charset());
        let mut xhtml = XhtmlContentHandler::with_context(handler, metadata, Some(context));
        xhtml.start_document()?;
        // Java's try/finally: </p> and the document end are written even
        // when the text fails (a write limit); the last failure wins
        let paragraph = match xhtml.start_element_named("p") {
            Err(e) => Err(e),
            Ok(()) => {
                let body = write_text(&mut reader, &mut xhtml);
                let p = xhtml.end_element_named("p");
                p.and(body)
            }
        };
        let document = xhtml.end_document();
        document.and(paragraph)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.txt.TXTParser"
    }

    fn as_encoding_detector_parser(&self) -> Option<&AbstractEncodingDetectorParser> {
        Some(&self.encoding_detector)
    }
}
