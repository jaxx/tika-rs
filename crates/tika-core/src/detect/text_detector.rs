// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.TextDetector`.

use std::io::{self, Read};

use crate::detect::{Detector, TextStatistics};
use crate::io::TikaInputStream;
use crate::java::io::InputStream;
use crate::metadata::Metadata;
use crate::mime::{MediaType, OCTET_STREAM, TEXT_PLAIN};
use crate::parser::ParseContext;

/// How many leading bytes are tested by default.
const DEFAULT_NUMBER_OF_BYTES_TO_TEST: usize = 512;

/// Plain text detection: `text/plain` if the start of the stream is
/// mostly ASCII or looks like UTF-8, else `application/octet-stream`.
/// Some control bytes (under 2%) are allowed if under 10% of the bytes
/// are above 7-bit ASCII. UTF-16 text is left to magic.
#[derive(Debug, Clone, Copy)]
pub struct TextDetector {
    bytes_to_test: usize,
}

impl Default for TextDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl TextDetector {
    pub fn new() -> Self {
        Self::with_bytes_to_test(DEFAULT_NUMBER_OF_BYTES_TO_TEST)
    }

    /// `new TextDetector(bytesToTest)`.
    pub fn with_bytes_to_test(bytes_to_test: usize) -> Self {
        TextDetector { bytes_to_test }
    }

    fn detect_marked(&self, tis: &mut TikaInputStream) -> io::Result<MediaType> {
        let mut stats = TextStatistics::new();
        let mut buffer = [0u8; 1024];
        let mut n = 0;
        while n < self.bytes_to_test {
            let len = (self.bytes_to_test - n).min(buffer.len());
            let m = tis.read(&mut buffer[..len])?;
            if m == 0 {
                break;
            }
            stats.add_data(&buffer[..m]);
            n += m;
        }
        Ok(if stats.is_mostly_ascii() || stats.looks_like_utf8() {
            TEXT_PLAIN.clone()
        } else {
            OCTET_STREAM.clone()
        })
    }
}

impl Detector for TextDetector {
    /// `metadata` and `context` are unused.
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        _metadata: &mut Metadata,
        _context: &ParseContext,
    ) -> io::Result<MediaType> {
        let Some(tis) = tis else {
            return Ok(OCTET_STREAM.clone());
        };
        tis.mark(self.bytes_to_test);
        let result = self.detect_marked(tis);
        // Java: finally { tis.reset(); } -- a failing reset wins
        tis.reset()?;
        result
    }
}
