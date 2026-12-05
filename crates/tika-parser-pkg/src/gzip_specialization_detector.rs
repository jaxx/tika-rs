// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.gzip.GZipSpecializationDetector`: gzip
//! whose content starts like a WARC, an ARC or a Blender file.

use std::io::{self, Read};

use tika_commons_compress::compressors::gzip::GzipCompressorInputStream;
use tika_core::detect::Detector;
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::mime::{MediaType, OCTET_STREAM};
use tika_core::parser::ParseContext;

/// `GZipSpecializationDetector`.
#[derive(Debug, Clone, Copy, Default)]
pub struct GZipSpecializationDetector;

impl GZipSpecializationDetector {
    /// `GZ`.
    pub fn gz() -> MediaType {
        MediaType::new("application", "gzip")
    }

    /// `WARC_GZ`.
    pub fn warc_gz() -> MediaType {
        MediaType::new("application", "warc+gz")
    }

    /// `ARC_GZ`.
    pub fn arc_gz() -> MediaType {
        MediaType::new("application", "arc+gz")
    }

    /// `BLENDER`.
    pub fn blender() -> MediaType {
        MediaType::new("application", "x-blender")
    }

    /// `detectSpecialization`: inflate what the first 1024 bytes hold, a
    /// byte at a time (a truncated stream still gives what precedes its
    /// end), and look at how it starts.
    fn detect_specialization(tis: &mut TikaInputStream) -> MediaType {
        let mut gzipped = vec![0u8; 1024];
        // IOUtils.copyLarge(input, gzippedBytes, 0, 1024), then reset
        let n = tis.peek(&mut gzipped).unwrap_or(0);
        gzipped.truncate(n);
        // only the start matters: the longest prefix looked for is 11 bytes
        let mut bytes = Vec::new();
        if let Ok(mut is) = GzipCompressorInputStream::new(io::Cursor::new(gzipped), false) {
            let mut b = [0u8; 1];
            while bytes.len() < 16 {
                match is.read(&mut b) {
                    Ok(1) => bytes.push(b[0]),
                    _ => break,
                }
            }
        }
        let s = String::from_utf8_lossy(&bytes);
        if s.starts_with("WARC/") {
            Self::warc_gz()
        } else if s.starts_with("filedesc://") {
            Self::arc_gz()
        } else if s.starts_with("BLENDER") {
            Self::blender()
        } else {
            Self::gz()
        }
    }
}

impl Detector for GZipSpecializationDetector {
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        _metadata: &mut Metadata,
        _context: &ParseContext,
    ) -> io::Result<MediaType> {
        let Some(tis) = tis else {
            return Ok(OCTET_STREAM.clone());
        };
        let mut first_two = [0u8; 2];
        // commons-compress IOUtils.readFully: a short read leaves zeros
        tis.peek(&mut first_two)?;
        let magic = (u16::from(first_two[1]) << 8) | u16::from(first_two[0]);
        // GZIPInputStream.GZIP_MAGIC
        if magic != 0x8b1f {
            return Ok(OCTET_STREAM.clone());
        }
        Ok(Self::detect_specialization(tis))
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.detect.gzip.GZipSpecializationDetector"
    }
}
