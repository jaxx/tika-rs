// SPDX-License-Identifier: Apache-2.0

//! `OpenDocumentDetector`: the type named by the `mimetype` entry.

use std::io::{self, Read};

use tika_commons_compress::archivers::zip::{ZipArchiveEntry, ZipFile};
use tika_core::io::TikaInputStream;
use tika_core::mime::MediaType;

use super::{StreamingDetectContext, ZipContainerDetector, read_bounded, utf8_string};

const MAX_MIME_TYPE: u64 = 1024;

/// `OpenDocumentDetector`.
#[derive(Debug, Default)]
pub struct OpenDocumentDetector;

impl ZipContainerDetector for OpenDocumentDetector {
    fn detect(&self, zip: &ZipFile, _tis: &mut TikaInputStream) -> io::Result<Option<MediaType>> {
        let Some(mimetype) = zip.get_entry("mimetype").filter(|e| e.get_size() > 0) else {
            return Ok(None);
        };
        // an IOException is no answer
        let read = zip.get_input_stream(mimetype).and_then(|mut stream| {
            let mut bytes = Vec::new();
            stream.read_to_end(&mut bytes)?;
            Ok(bytes)
        });
        Ok(read
            .ok()
            .and_then(|bytes| MediaType::parse(&utf8_string(&bytes))))
    }

    fn streaming_detect_update(
        &self,
        zae: &ZipArchiveEntry,
        zis: &mut dyn Read,
        _detect_context: &mut StreamingDetectContext,
    ) -> io::Result<Option<MediaType>> {
        if zae.get_name() != "mimetype" {
            return Ok(None);
        }
        // can't rely on zae.getSize to determine if there is any content
        let bytes = read_bounded(zis, MAX_MIME_TYPE)?;
        if bytes.is_empty() {
            return Ok(None);
        }
        Ok(MediaType::parse(&utf8_string(&bytes)))
    }

    fn streaming_detect_final(
        &self,
        _detect_context: &mut StreamingDetectContext,
    ) -> Option<MediaType> {
        None
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.detect.zip.OpenDocumentDetector"
    }
}
