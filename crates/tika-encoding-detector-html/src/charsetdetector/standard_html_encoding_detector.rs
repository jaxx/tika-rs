// SPDX-License-Identifier: Apache-2.0

//! Port of `charsetdetector.StandardHtmlEncodingDetector`.

use std::io::{self, Read};

use tika_core::detect::{EncodingDetector, EncodingResult, MetadataCharsetDetector, ResultType};
use tika_core::io::TikaInputStream;
use tika_core::java::io::InputStream;
use tika_core::metadata::Metadata;
use tika_core::parser::ParseContext;

use super::pre_scanner::PreScanner;

const META_TAG_BUFFER_SIZE: i32 = 65536;

/// `StandardHtmlEncodingDetector`: the charset the transport declares
/// (`Content-Type`, then `Content-Encoding`), else what the WHATWG
/// prescan of the first [`get_mark_limit`](Self::get_mark_limit) bytes
/// finds. Not registered (Java `spi = false`).
#[derive(Debug, Clone)]
pub struct StandardHtmlEncodingDetector {
    mark_limit: i32,
}

impl Default for StandardHtmlEncodingDetector {
    fn default() -> Self {
        StandardHtmlEncodingDetector {
            mark_limit: META_TAG_BUFFER_SIZE,
        }
    }
}

impl StandardHtmlEncodingDetector {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_mark_limit(&self) -> i32 {
        self.mark_limit
    }

    pub fn set_mark_limit(&mut self, mark_limit: i32) {
        self.mark_limit = mark_limit;
    }
}

/// Reads up to `limit` bytes; a failing read ends them (the prescan takes
/// Java's `IOException` as the end).
fn read_head(tis: &mut TikaInputStream, limit: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut buf = [0u8; 8192];
    while bytes.len() < limit {
        let want = buf.len().min(limit - bytes.len());
        match tis.read(&mut buf[..want]) {
            Ok(0) => break,
            Ok(n) => bytes.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    bytes
}

impl EncodingDetector for StandardHtmlEncodingDetector {
    /// Java dereferences a `null` stream; with none, only the metadata
    /// speaks.
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> io::Result<Vec<EncodingResult>> {
        // Java: a BoundedInputStream with a negative max count is unbounded
        let limit = usize::try_from(self.mark_limit).unwrap_or(usize::MAX);
        let mut detected = MetadataCharsetDetector::charset_from_content_type(metadata)
            .or_else(|| MetadataCharsetDetector::charset_from_content_encoding(metadata));
        if let Some(tis) = tis {
            tis.mark(limit);
            if detected.is_none() {
                let head = read_head(tis, limit);
                detected = PreScanner::new(&head).scan();
            }
            tis.reset()?;
        }
        Ok(detected
            .map(|cs| {
                vec![EncodingResult::with_type(
                    cs,
                    1.0,
                    Some(cs.name()),
                    ResultType::Declarative,
                )]
            })
            .unwrap_or_default())
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.html.charsetdetector.StandardHtmlEncodingDetector"
    }
}
