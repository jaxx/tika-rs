// SPDX-License-Identifier: Apache-2.0

//! `StarOfficeDetector`: StarOffice/OpenOffice.org 1.x documents and
//! extensions, from `META-INF/manifest.xml`.

use std::io::{self, Read};

use tika_commons_compress::archivers::zip::{ZipArchiveEntry, ZipFile};
use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::mime::MediaType;
use tika_core::parser::ParseContext;
use tika_core::sax::{Attributes, ContentHandler, SaxResult};
use tika_core::utils::xml_reader_utils;

use super::{StreamingDetectContext, ZipContainerDetector, application, read_bounded};

const MAX_MANIFEST: u64 = 20 * 1024 * 1024;
const MANIFEST: &str = "META-INF/manifest.xml";

/// `STAR_OFFICE_X`: a manifest media type to the document's type.
fn star_office_x(media_type: &str) -> Option<MediaType> {
    let subtype = match media_type {
        "application/vnd.sun.xml.writer" => "vnd.sun.xml.writer",
        "application/vnd.sun.xml.calc" => "vnd.sun.xml.calc",
        "application/vnd.sun.xml.draw" => "vnd.sun.xml.draw",
        "application/vnd.sun.xml.impress" => "vnd.sun.xml.impress",
        "application/vnd.sun.star.configuration-data" => "vnd.openofficeorg.extension",
        _ => return None,
    };
    Some(application(subtype))
}

/// `StarOfficeDetector`.
#[derive(Debug, Default)]
pub struct StarOfficeDetector;

/// `detectStarOfficeX(is)`: parses the manifest; any failure is no answer.
fn detect_star_office_x(is: &mut dyn Read) -> Option<MediaType> {
    let mut handler = StarOfficeXHandler::default();
    let _ = xml_reader_utils::parse_sax(is, &mut handler, Some(&ParseContext::new()));
    handler.media_type
}

impl ZipContainerDetector for StarOfficeDetector {
    fn detect(&self, zip: &ZipFile, _tis: &mut TikaInputStream) -> io::Result<Option<MediaType>> {
        let Some(zae) = zip.get_entry(MANIFEST) else {
            return Ok(None);
        };
        // opening the entry can fail; reading it cannot (the parse swallows it)
        let mut stream = zip.get_input_stream(zae)?;
        Ok(detect_star_office_x(&mut stream))
    }

    fn streaming_detect_update(
        &self,
        zae: &ZipArchiveEntry,
        zis: &mut dyn Read,
        _detect_context: &mut StreamingDetectContext,
    ) -> io::Result<Option<MediaType>> {
        if zae.get_name() != MANIFEST {
            return Ok(None);
        }
        // copied first, as Java does (TIKA-3061)
        let bytes = read_bounded(zis, MAX_MANIFEST)?;
        Ok(detect_star_office_x(&mut bytes.as_slice()))
    }

    fn streaming_detect_final(
        &self,
        _detect_context: &mut StreamingDetectContext,
    ) -> Option<MediaType> {
        None
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.detect.zip.StarOfficeDetector"
    }
}

/// `StarOfficeXHandler`: stops at the first `file-entry` naming a
/// StarOffice type, or the root entry of an empty type (autotext).
#[derive(Default)]
struct StarOfficeXHandler {
    media_type: Option<MediaType>,
}

impl ContentHandler for StarOfficeXHandler {
    fn start_element(
        &mut self,
        _uri: &str,
        local_name: &str,
        _q_name: &str,
        attrs: &Attributes,
    ) -> SaxResult {
        if local_name != "file-entry" {
            return Ok(());
        }
        let mut media_type_string = None;
        let mut full_path = None;
        for i in 0..attrs.get_length() {
            match attrs.get_local_name(i) {
                Some("media-type") => {
                    media_type_string = attrs.get_value(i);
                    if let Some(mt) = media_type_string.and_then(star_office_x) {
                        self.media_type = Some(mt);
                        return Err(TikaError::StoppingEarly);
                    }
                }
                Some("full-path") => full_path = attrs.get_value(i),
                _ => {}
            }
        }
        if media_type_string == Some("") && full_path == Some("/") {
            // BAU
            self.media_type = Some(application("vnd.openofficeorg.autotext"));
            return Err(TikaError::StoppingEarly);
        }
        Ok(())
    }
}
