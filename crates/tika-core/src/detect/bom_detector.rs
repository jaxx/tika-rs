// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.BOMDetector`.

use std::io::{self, Read};

use crate::detect::encoding_detector::{EncodingDetector, EncodingResult, ResultType};
use crate::io::TikaInputStream;
use crate::java::io::{InputStream, io_utils_skip_fully};
use crate::java::nio::charset::Charset;
use crate::metadata::Metadata;
use crate::parser::ParseContext;

/// The byte-order marks, UTF-32 before UTF-16 (`FF FE 00 00` is both).
const BOMS: [(&[u8], &str); 5] = [
    (&[0xEF, 0xBB, 0xBF], "UTF-8"),
    (&[0x00, 0x00, 0xFE, 0xFF], "UTF-32BE"),
    (&[0xFF, 0xFE, 0x00, 0x00], "UTF-32LE"),
    (&[0xFE, 0xFF], "UTF-16BE"),
    (&[0xFF, 0xFE], "UTF-16LE"),
];

const MIN_BYTES: usize = 2;
const PROBE_BYTES: usize = 8192;

/// `BOMDetector`: the charset a byte-order mark names, when the bytes
/// after it decode cleanly in it. A BOM is a hint, not a declaration: a
/// statistical result with confidence [`CONFIDENCE`](Self::CONFIDENCE).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BomDetector;

fn charset(name: &str) -> Charset {
    Charset::for_name(name).expect("a JDK charset")
}

/// `IOUtils.read(tis, buf)`: fills `buf` unless the stream ends first.
fn read_fully(tis: &mut TikaInputStream, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match tis.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

/// Reads up to `limit` bytes and resets the stream.
fn peek_bytes(tis: &mut TikaInputStream, limit: usize) -> io::Result<Vec<u8>> {
    let mut buf = vec![0u8; limit];
    tis.mark(limit);
    let read = read_fully(tis, &mut buf);
    tis.reset()?;
    buf.truncate(read?);
    Ok(buf)
}

impl BomDetector {
    pub const CONFIDENCE: f32 = 0.9;

    /// `bomLength(bytes)`: the length of the BOM `bytes` start with, or 0.
    pub fn bom_length(bytes: &[u8]) -> usize {
        BOMS.iter()
            .find(|(bom, _)| bytes.starts_with(bom))
            .map_or(0, |(bom, _)| bom.len())
    }

    /// `skipForeignBom(tis, charset)`: skips a BOM at the stream's
    /// position unless it names `charset` (or `charset` is the
    /// byte-order-neutral form that reads it).
    pub fn skip_foreign_bom(tis: &mut TikaInputStream, charset: Charset) -> io::Result<()> {
        let head = peek_bytes(tis, 4)?;
        let mut skip = 0;
        for (bom, name) in BOMS {
            if head.starts_with(bom) {
                if is_own_bom(name, charset) {
                    return Ok(());
                }
                skip = skip.max(bom.len());
            }
        }
        io_utils_skip_fully(tis, skip as i64)
    }
}

/// `isOwnBom`.
fn is_own_bom(bom: &str, charset: Charset) -> bool {
    let cs = charset.name();
    bom == cs || (bom.starts_with(cs) && (cs == "UTF-16" || cs == "UTF-32"))
}

/// `bodyDecodes`: a strict decode of the bytes after the BOM. A sequence
/// cut off by the probe limit is fine, one cut off by the end of the
/// stream is not; U+FFFE and U+FFFF never occur in text.
fn body_decodes(bytes: &[u8], offset: usize, cs: Charset, end_of_input: bool) -> bool {
    let Some(mut decoder) = cs.new_decoder() else {
        return false;
    };
    let mut out = String::new();
    if decoder
        .decode_strict(&bytes[offset..], end_of_input, &mut out)
        .is_err()
    {
        return false;
    }
    !out.contains(['\u{FFFE}', '\u{FFFF}'])
}

impl EncodingDetector for BomDetector {
    /// Java dereferences a `null` stream; with none, there is no BOM.
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        _metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> io::Result<Vec<EncodingResult>> {
        let Some(tis) = tis else {
            return Ok(Vec::new());
        };
        let head = peek_bytes(tis, 4)?;
        if head.len() < MIN_BYTES || Self::bom_length(&head) == 0 {
            return Ok(Vec::new());
        }
        let bytes = peek_bytes(tis, PROBE_BYTES)?;
        let end_of_input = bytes.len() < PROBE_BYTES;
        for (bom, name) in BOMS {
            // FF FE 00 00 is also a UTF-16LE BOM followed by U+0000: fall
            // through to UTF-16 if the body isn't valid UTF-32
            let cs = charset(name);
            if bytes.starts_with(bom) && body_decodes(&bytes, bom.len(), cs, end_of_input) {
                return Ok(vec![EncodingResult::with_type(
                    cs,
                    Self::CONFIDENCE,
                    Some(cs.name()),
                    ResultType::Statistical,
                )]);
            }
        }
        Ok(Vec::new())
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.detect.BOMDetector"
    }
}
