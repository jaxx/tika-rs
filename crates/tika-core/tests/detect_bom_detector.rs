// SPDX-License-Identifier: Apache-2.0

//! Port of `BOMDetectorTest`.

use std::io::Read;
use std::sync::Arc;

use tika_core::detect::{
    AutoDetectReader, BomDetector, EncodingDetector, EncodingResult, FnEncodingDetector, ResultType,
};
use tika_core::io::TikaInputStream;
use tika_core::java::io::Reader;
use tika_core::java::nio::charset::Charset;
use tika_core::metadata::Metadata;
use tika_core::parser::ParseContext;

const UTF_8: &[u8] = &[0xEF, 0xBB, 0xBF];
const UTF_16BE: &[u8] = &[0xFE, 0xFF];
const UTF_16LE: &[u8] = &[0xFF, 0xFE];
const UTF_32BE: &[u8] = &[0x00, 0x00, 0xFE, 0xFF];
const UTF_32LE: &[u8] = &[0xFF, 0xFE, 0x00, 0x00];

fn cs(name: &str) -> Charset {
    Charset::for_name(name).unwrap()
}

fn detect(bytes: &[u8]) -> Vec<EncodingResult> {
    let mut tis = TikaInputStream::from_bytes(bytes.to_vec());
    BomDetector
        .detect(
            Some(&mut tis),
            &mut Metadata::new(),
            &mut ParseContext::new(),
        )
        .unwrap()
}

fn with_bom(bom: &[u8], body: &[u8]) -> Vec<u8> {
    [bom, body].concat()
}

/// `" "` in each BOM's charset.
fn space(name: &str) -> &'static [u8] {
    match name {
        "UTF-8" => b" ",
        "UTF-16BE" => &[0, 0x20],
        "UTF-16LE" => &[0x20, 0],
        "UTF-32BE" => &[0, 0, 0, 0x20],
        "UTF-32LE" => &[0x20, 0, 0, 0],
        _ => unreachable!(),
    }
}

// Java: BOMDetectorTest#testBasic
#[test]
fn test_basic() {
    for (bom, name) in [
        (UTF_8, "UTF-8"),
        (UTF_16BE, "UTF-16BE"),
        (UTF_16LE, "UTF-16LE"),
        (UTF_32BE, "UTF-32BE"),
        (UTF_32LE, "UTF-32LE"),
    ] {
        // BOM plus 100 spaces in the BOM's own charset
        let bytes = with_bom(bom, &space(name).repeat(100));
        // (Java first checks commons-io's BOMInputStream finds the same BOM)
        assert_eq!(bom.len(), BomDetector::bom_length(&bytes), "{name}");
        let mut tis = TikaInputStream::from_bytes(bytes);
        let results = BomDetector
            .detect(
                Some(&mut tis),
                &mut Metadata::new(),
                &mut ParseContext::new(),
            )
            .unwrap();
        assert_eq!(cs(name), results[0].get_charset());
        // the stream is where it was
        let mut rest = Vec::new();
        tis.read_to_end(&mut rest).unwrap();
        assert_eq!(100 * space(name).len() + bom.len(), rest.len());
    }
}

// Java: BOMDetectorTest#testShort
#[test]
fn test_short() {
    for bom in [UTF_8, UTF_16BE, UTF_16LE, UTF_16BE, UTF_32LE] {
        assert!(detect(&[bom[0], 32, 32]).is_empty());
    }
}

// Java: BOMDetectorTest#testHintNotDeclaration
#[test]
fn test_hint_not_declaration() {
    let r = &detect(&with_bom(UTF_8, "café".as_bytes()))[0];
    assert_eq!(ResultType::Statistical, r.get_result_type());
}

// Java: BOMDetectorTest#testLyingBom
#[test]
fn test_lying_bom() {
    // UTF-8 BOM before a windows-1252 body: not valid UTF-8
    let body: Vec<u8> = "café crème brûlée".chars().map(|c| c as u8).collect();
    assert!(detect(&with_bom(UTF_8, &body)).is_empty());
    // UTF-16LE BOM before a lone low surrogate
    assert!(detect(&with_bom(UTF_16LE, &[0x41, 0x00, 0x00, 0xDC, 0x42, 0x00])).is_empty());
    // UTF-32LE BOM whose body isn't UTF-32 falls through to UTF-16LE
    let le16: Vec<u8> = "\u{0}abc"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert_eq!(
        cs("UTF-16LE"),
        detect(&with_bom(UTF_16LE, &le16))[0].get_charset()
    );
}

// Java: BOMDetectorTest#testTruncatedSequenceAtProbeEnd
#[test]
fn test_truncated_sequence_at_probe_end() {
    let mut body = vec![b'a'; 8189]; // BOM + body = the 8192-byte probe
    *body.last_mut().unwrap() = 0xE2; // a 3-byte UTF-8 sequence, cut off
    assert_eq!(
        cs("UTF-8"),
        detect(&with_bom(UTF_8, &body))[0].get_charset()
    );
}

// Java: BOMDetectorTest#testTruncatedSequenceAtEndOfStream
#[test]
fn test_truncated_sequence_at_end_of_stream() {
    assert!(detect(&with_bom(UTF_8, &[b'a', b'b', b'c', 0xE2])).is_empty());
}

fn read_as(bytes: &[u8], charset: &str) -> String {
    let charset = cs(charset);
    let fixed = FnEncodingDetector(
        move |_: Option<&mut TikaInputStream>, _: &mut Metadata, _: &mut ParseContext| {
            Ok(vec![EncodingResult::new(charset, 1.0)])
        },
    );
    let fixed: Arc<dyn EncodingDetector> = Arc::new(fixed);
    let mut tis = TikaInputStream::from_bytes(bytes.to_vec());
    let mut reader = AutoDetectReader::new(&mut tis, &mut Metadata::new(), &*fixed).unwrap();
    reader.read_to_string().unwrap()
}

// Java: BOMDetectorTest#testReaderSkipsForeignBom
#[test]
fn test_reader_skips_foreign_bom() {
    let latin1 = [b'c', b'a', b'f', 0xE9];
    // ISO-8859-2 reads EF BB BF as "ď»ż"
    assert_eq!("café", read_as(&with_bom(UTF_8, &latin1), "ISO-8859-2"));
    assert_eq!("café", read_as(&with_bom(UTF_16LE, &latin1), "ISO-8859-1"));
    assert_eq!(
        "café",
        read_as(&with_bom(UTF_8, "café".as_bytes()), "UTF-8")
    );
    // the byte-order-neutral decoder needs its BOM
    let le16 = |s: &str| -> Vec<u8> { s.encode_utf16().flat_map(u16::to_le_bytes).collect() };
    assert_eq!(
        "café",
        read_as(&with_bom(UTF_16LE, &le16("café")), "UTF-16")
    );
    // FF FE 00 00 under UTF-16LE is a BOM and U+0000, not a UTF-32LE BOM
    assert_eq!(
        "\u{0}café",
        read_as(&with_bom(UTF_16LE, &le16("\u{0}café")), "UTF-16LE")
    );
}
