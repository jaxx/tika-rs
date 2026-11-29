// SPDX-License-Identifier: Apache-2.0

//! Port of Java's tika-encoding-detector-mojibuster
//! (`org.apache.tika.ml.chardetect`): the statistical charset detector of
//! the default chain, and the byte-level rules and probes it runs on.

pub mod adaptive_probe;
pub mod charset_confusables;
pub mod cjk_decode_validator;
pub mod decode_equivalence;
pub mod evidence_probe;
pub mod hashed_ngram_encoding_detector;
pub mod hashed_ngram_model;
pub mod html_byte_stripper;
pub mod structural_encoding_rules;
pub mod wide_unicode_detector;

/// `IOUtils.read(input, buf)`: fills `buf` unless the stream ends first.
fn read_fully(input: &mut dyn std::io::Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match input.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(m) => n += m,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}
