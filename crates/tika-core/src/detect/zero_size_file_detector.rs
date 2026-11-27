// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.ZeroSizeFileDetector`.

use std::io::{self, Read};

use crate::detect::Detector;
use crate::io::TikaInputStream;
use crate::java::io::InputStream;
use crate::metadata::Metadata;
use crate::mime::{EMPTY, MediaType, OCTET_STREAM};
use crate::parser::ParseContext;

/// `application/x-empty` for a stream with no bytes, else
/// `application/octet-stream`.
#[derive(Debug, Default, Clone, Copy)]
pub struct ZeroSizeFileDetector;

impl ZeroSizeFileDetector {
    pub fn new() -> Self {
        ZeroSizeFileDetector
    }
}

impl Detector for ZeroSizeFileDetector {
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        _metadata: &mut Metadata,
        _context: &ParseContext,
    ) -> io::Result<MediaType> {
        if let Some(tis) = tis {
            tis.mark(1);
            let mut b = [0u8; 1];
            let read = tis.read(&mut b);
            // Java: finally { tis.reset(); } -- a failing reset wins
            tis.reset()?;
            if read? == 0 {
                return Ok(EMPTY.clone());
            }
        }
        Ok(OCTET_STREAM.clone())
    }
}
