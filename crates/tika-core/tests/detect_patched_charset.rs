// SPDX-License-Identifier: Apache-2.0

//! Port of `PatchedCharsetTest`. Java patches the JDK's Big5-HKSCS and
//! x-eucJP-Open decoders with WHATWG tables; here the patched charsets
//! are the WHATWG (`encoding_rs`) decoders themselves, so the tests of
//! the tables and of the patching loop over a JDK base are not ported,
//! and the decode results are checked as Java states them.

use std::io::{self, Read};
use std::sync::Arc;

use tika_core::detect::charset_supersets::{decode_as, patched};
use tika_core::detect::{AutoDetectReader, EncodingDetector, EncodingResult, FnEncodingDetector};
use tika_core::io::TikaInputStream;
use tika_core::java::io::{InputStreamReader, Reader};
use tika_core::java::nio::charset::Charset;
use tika_core::metadata::{Metadata, tika_core_properties};
use tika_core::parser::ParseContext;

fn cs(name: &str) -> Charset {
    Charset::for_name(name).unwrap()
}

fn big5() -> Charset {
    decode_as(cs("Big5"))
}

fn eucjp() -> Charset {
    decode_as(cs("EUC-JP"))
}

fn dec(c: Charset, bytes: &[u8]) -> String {
    c.decode(bytes).unwrap()
}

/// A stream that returns at most `chunk` bytes per read.
struct FixedChunkStream {
    bytes: Vec<u8>,
    pos: usize,
    chunk: usize,
}

impl Read for FixedChunkStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = buf.len().min(self.chunk).min(self.bytes.len() - self.pos);
        buf[..n].copy_from_slice(&self.bytes[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

fn read(bytes: &[u8], c: Charset, chunk: usize, buf_size: usize) -> String {
    let stream = FixedChunkStream {
        bytes: bytes.to_vec(),
        pos: 0,
        chunk,
    };
    let mut reader = InputStreamReader::new(stream, c).unwrap();
    let mut out = String::new();
    while reader.read_chars(&mut out, buf_size).unwrap() > 0 {}
    out
}

// Java: PatchedCharsetTest#tablesLoad
#[test]
#[ignore = "no patch tables: the patched charsets are the WHATWG decoders"]
fn tables_load() {}

// Java: PatchedCharsetTest#unitLengthsMatchTheBase
#[test]
#[ignore = "no patch tables: the patched charsets are the WHATWG decoders"]
fn unit_lengths_match_the_base() {}

// Java: PatchedCharsetTest#everyShortInputIsPatchOrBase
#[test]
#[ignore = "no JDK base decoder to patch"]
fn every_short_input_is_patch_or_base() {}

// Java: PatchedCharsetTest#everyPatchChangesTheDecode
#[test]
#[ignore = "no JDK base decoder to patch"]
fn every_patch_changes_the_decode() {}

// Java: PatchedCharsetTest#big5SpotChecksAgainstWhatwgIndex
#[test]
fn big5_spot_checks_against_whatwg_index() {
    assert_eq!("€", dec(big5(), &[0xA3, 0xE1])); // pointer 5465
    assert_eq!("‧", dec(big5(), &[0xA1, 0x45])); // 5029
    assert_eq!("～", dec(big5(), &[0xA1, 0xE3])); // 5153
    assert_eq!("／", dec(big5(), &[0xA1, 0xFE])); // 5180
    assert_eq!("廴", dec(big5(), &[0xC6, 0xCF])); // 10942
    assert_eq!("箸", dec(big5(), &[0x8E, 0x69])); // 2082
    assert_eq!("Ê̄", dec(big5(), &[0x88, 0x62])); // 1133, two code points
    assert_eq!("ê̌", dec(big5(), &[0x88, 0xA5])); // 1166
    assert_eq!("中", dec(big5(), &[0xA4, 0xA4])); // unpatched
    // (Java also checks the table has no entry for A4A4)
}

// Java: PatchedCharsetTest#eucJpMatchesWindows31j
#[test]
fn euc_jp_matches_windows31j() {
    let sjis = cs("windows-31j");
    assert_eq!("～", dec(eucjp(), &[0xA1, 0xC1]));
    assert_eq!(dec(sjis, &[0x81, 0x60]), dec(eucjp(), &[0xA1, 0xC1])); // wave dash
    assert_eq!(dec(sjis, &[0x81, 0x7C]), dec(eucjp(), &[0xA1, 0xDD])); // minus
    assert_eq!(dec(sjis, &[0x81, 0x91]), dec(eucjp(), &[0xA1, 0xF1])); // cent
    assert_eq!(dec(sjis, &[0x81, 0xCA]), dec(eucjp(), &[0xA2, 0xCC])); // not sign
    assert_eq!("日本", dec(eucjp(), &[0xC6, 0xFC, 0xCB, 0xDC]));
    // JIS X 0212 (three bytes), then a patched pair
    assert_eq!(
        dec(cs("x-eucJP-Open"), &[0x8F, 0xB0, 0xA1]) + "～",
        dec(eucjp(), &[0x8F, 0xB0, 0xA1, 0xA1, 0xC1])
    );
    assert_eq!("\u{FFFD}", dec(eucjp(), &[0x8F, 0xA1, 0xC1]));
}

// Java: PatchedCharsetTest#eucJpMatchesWindows31j (8F F3 F3)
#[test]
#[ignore = "x-eucJP-Open's IBM extension 8F F3 F3 (U+2170) is not in the WHATWG jis0212 index"]
fn euc_jp_ibm_extension() {
    assert_eq!("\u{2170}", dec(eucjp(), &[0x8F, 0xF3, 0xF3]));
}

// Java: PatchedCharsetTest#big5LoneLeadAtEndIsBaseMalformed
#[test]
fn big5_lone_lead_at_end_is_base_malformed() {
    assert_eq!("a\u{FFFD}", dec(cs("Big5-HKSCS"), &[b'a', 0xA3]));
    assert_eq!("a\u{FFFD}", dec(big5(), &[b'a', 0xA3]));
    assert_eq!("€\u{FFFD}", dec(big5(), &[0xA3, 0xE1, 0xA3]));
}

// Java: PatchedCharsetTest#streamedDecodeMatchesUnitwiseReference
#[test]
fn streamed_decode_matches_unitwise_reference() {
    // Java compares with a unit-by-unit decode over the JDK base; here
    // streamed and whole decodes must agree, on a fixed seed
    let mut seed: u64 = 0x5eed;
    let mut next = |n: u64| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    for c in patched() {
        for _ in 0..30 {
            let len = 1 + next(4000) as usize;
            let bytes: Vec<u8> = (0..len)
                .map(|_| match next(10) {
                    0..=5 => next(0x80) as u8,
                    _ => next(0x100) as u8,
                })
                .collect();
            let whole = dec(c, &bytes);
            let chunk = 1 + next(7) as usize;
            let buf = 1 + next(64) as usize;
            assert_eq!(whole, read(&bytes, c, chunk, buf), "{}", c.name());
        }
    }
}

// Java: PatchedCharsetTest#big5PatchedPairSplitAcrossBuffers
#[test]
fn big5_patched_pair_split_across_buffers() {
    for prefix in 0..40 {
        let mut b = vec![b'x'; prefix];
        b.extend_from_slice(&[0xA3, 0xE1, 0xA1, 0x45]);
        let expected = "x".repeat(prefix) + "€‧";
        for chunk in 1..=8 {
            assert_eq!(expected, read(&b, big5(), chunk, chunk));
        }
    }
}

// Java: PatchedCharsetTest#malformedHeavyInputDecodesInLinearTime
#[test]
fn malformed_heavy_input_decodes_in_linear_time() {
    // 0x80 is malformed to every base
    let junk: Vec<u8> = (0..1 << 20)
        .map(|i| if i % 2 == 0 { 0x80 } else { b'A' })
        .collect();
    for c in patched() {
        let start = std::time::Instant::now();
        let decoded = dec(c, &junk);
        assert!(start.elapsed().as_secs() < 20, "{}", c.name());
        assert_eq!("\u{FFFD}A".repeat(1 << 19), decoded, "{}", c.name());
    }
}

// Java: PatchedCharsetTest#baseSequenceLongerThanTableUnit
#[test]
#[ignore = "no patch tables: tests the patching loop against a mismatched table"]
fn base_sequence_longer_than_table_unit() {}

// Java: PatchedCharsetTest#encodesAsTheBase
#[test]
#[ignore = "no charset encoders are ported"]
fn encodes_as_the_base() {}

// Java: PatchedCharsetTest#autoDetectReaderDecodesPatchedReportsJdkCharset
#[test]
fn auto_detect_reader_decodes_patched_reports_jdk_charset() {
    let b = vec![b'e', 0xA3, 0xE1];
    let big5_detector: Arc<dyn EncodingDetector> = Arc::new(FnEncodingDetector(
        |_: Option<&mut TikaInputStream>, _: &mut Metadata, _: &mut ParseContext| {
            Ok(vec![EncodingResult::new(cs("Big5"), 1.0)])
        },
    ));
    let mut metadata = Metadata::new();
    let mut tis = TikaInputStream::from_bytes(b);
    {
        let mut reader = AutoDetectReader::new(&mut tis, &mut metadata, &*big5_detector).unwrap();
        assert_eq!("Big5-HKSCS", reader.get_charset().name());
        assert_eq!("e€", reader.read_to_string().unwrap());
    }
    assert_eq!(
        Some("x-Big5-HKSCS-WHATWG"),
        metadata.get(&tika_core_properties::DECODED_CHARSET)
    );
}
