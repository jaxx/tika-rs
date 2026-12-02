// SPDX-License-Identifier: Apache-2.0

//! Port of `ToleratedUtf8StructuralRegressionTest` (TIKA-4810): a long,
//! overwhelmingly UTF-8 probe with a tolerated error is still promoted to
//! STRUCTURAL UTF-8, a short one (a zip entry name) is not.

mod common;

use common::get_bytes;
use tika_core::detect::{EncodingResult, ResultType};
use tika_encoding_detector_mojibuster::MojibusterEncodingDetector;

const BENGALI_SENTENCE: &str = "সেমিতে ক্রোয়েশিয়া টাইব্রেকারে রাশিয়াকে হারিয়ে ফাইনালে উঠেছে। ";

fn detect(probe: &[u8]) -> Vec<EncodingResult> {
    MojibusterEncodingDetector::new()
        .unwrap()
        .detect_bytes(probe)
}

fn has_structural_utf8(results: &[EncodingResult]) -> bool {
    results
        .iter()
        .any(|r| r.get_charset().name() == "UTF-8" && r.get_result_type() == ResultType::Structural)
}

/// A declared-windows-1252 HTML page, genuinely UTF-8, with one stray raw ©.
fn build_probe(repeat_count: usize) -> Vec<u8> {
    let mut bo = b"<html><head><meta http-equiv=\"Content-Type\" \
                   content=\"text/html; charset=windows-1252\">"
        .to_vec();
    bo.extend_from_slice(b"<meta name=\"copyright\" content=\"");
    bo.push(0xA9); // raw © byte: invalid as a UTF-8 lead
    bo.extend_from_slice(b" 2013\"></head><body><title>");
    bo.extend_from_slice(BENGALI_SENTENCE.repeat(repeat_count).as_bytes());
    bo.extend_from_slice(b"</title></body></html>");
    bo
}

// Java: ToleratedUtf8StructuralRegressionTest#longDocumentWithOneStrayByteIsStillUtf8
#[test]
fn long_document_with_one_stray_byte_is_still_utf8() {
    let results = detect(&build_probe(30));
    assert!(
        has_structural_utf8(&results),
        "A long, overwhelmingly UTF-8 document with a single tolerated error byte \
         must still yield a STRUCTURAL UTF-8 candidate; results were: {results:?}"
    );
}

// Java: ToleratedUtf8StructuralRegressionTest#shortProbeWithOneStrayByteIsNotPromoted
#[test]
fn short_probe_with_one_stray_byte_is_not_promoted() {
    let mut probe = vec![0xA9]; // raw © byte: invalid as a UTF-8 lead
    probe.extend_from_slice("café-Köln.txt".as_bytes());
    let results = detect(&probe);
    assert!(
        !has_structural_utf8(&results),
        "A short probe shaped like a zip entry name must not be promoted to \
         STRUCTURAL UTF-8 on a single tolerated error alone; results were: {results:?}"
    );
}

// Java: ToleratedUtf8StructuralRegressionTest#chineseGbkFilenameIsNotPromotedToUtf8
#[test]
fn chinese_gbk_filename_is_not_promoted_to_utf8() {
    let results = detect(&get_bytes("说明.txt", "GBK"));
    assert!(!has_structural_utf8(&results), "results were: {results:?}");
    assert!(
        results
            .iter()
            .any(|r| r.get_charset().name().starts_with("GB")),
        "Expected a GB18030/GBK candidate; results were: {results:?}"
    );
}

// Java: ToleratedUtf8StructuralRegressionTest#sauteFilenameIsNotPromotedToUtf8
#[test]
fn saute_filename_is_not_promoted_to_utf8() {
    let results = detect(&get_bytes("Sauté.txt", "windows-1252"));
    assert!(!has_structural_utf8(&results), "results were: {results:?}");
}
