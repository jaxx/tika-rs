// SPDX-License-Identifier: Apache-2.0

//! `StreamingZipContainerDetector`.

use std::io;
use std::sync::Arc;

use tika_core::detect::Detector;
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::mime::{MediaType, OCTET_STREAM};
use tika_core::parser::ParseContext;

use super::default_zip_container_detector::{
    MIN_BUFFER_SIZE, detect_archive_format, detect_compressor_format, detect_streaming,
    is_zip_archive, tiff,
};
use super::{ZipContainerDetector, zip_container_detectors};

/// `StreamingZipContainerDetector`: [`DefaultZipContainerDetector`](super::DefaultZipContainerDetector)
/// that always streams the entries, never opening the central directory.
/// It leaves the stream where the streaming stopped (Java does not reset
/// it) and sets no metadata hints.
#[derive(Debug, Clone)]
pub struct StreamingZipContainerDetector {
    static_zip_detectors: Vec<Arc<dyn ZipContainerDetector>>,
}

impl Default for StreamingZipContainerDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl StreamingZipContainerDetector {
    pub fn new() -> Self {
        Self::with_detectors(zip_container_detectors())
    }

    pub fn with_detectors(zip_detectors: Vec<Arc<dyn ZipContainerDetector>>) -> Self {
        StreamingZipContainerDetector {
            static_zip_detectors: zip_detectors,
        }
    }
}

impl Detector for StreamingZipContainerDetector {
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        _context: &ParseContext,
    ) -> io::Result<MediaType> {
        let Some(tis) = tis else {
            return Ok(OCTET_STREAM.clone());
        };
        let mut prefix = [0u8; MIN_BUFFER_SIZE];
        let length = tis.peek(&mut prefix)?;
        let t = detect_archive_format(&prefix, length);
        if t == tiff() {
            return Ok(t);
        }
        if is_zip_archive(&t) {
            // a data descriptor retry resets to the prefix's mark
            return detect_streaming(&self.static_zip_detectors, tis, metadata, false);
        }
        if t != *OCTET_STREAM {
            return Ok(t);
        }
        Ok(detect_compressor_format(&prefix, length))
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.detect.zip.StreamingZipContainerDetector"
    }
}
