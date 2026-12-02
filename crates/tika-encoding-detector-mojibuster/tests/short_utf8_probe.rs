// SPDX-License-Identifier: Apache-2.0

//! Port of `ShortUtf8ProbeTest`: short clean UTF-8 is UTF-8 even when the
//! model calls it binary (it does for the Greek probe). The grammar check's
//! STRUCTURAL candidate does not depend on the model.

use tika_encoding_detector_mojibuster::MojibusterEncodingDetector;

fn assert_utf8(text: &str) {
    let probe = &text.as_bytes()[..32];
    let results = MojibusterEncodingDetector::new()
        .unwrap()
        .detect_bytes(probe);
    assert!(!results.is_empty());
    assert_eq!("UTF-8", results[0].get_charset().name(), "{results:?}");
}

// Java: ShortUtf8ProbeTest#greek32Bytes
#[test]
fn greek32_bytes() {
    assert_utf8("Η Ελλάδα είναι χώρα της νοτιοανατολικής Ευρώπης.");
}

// Java: ShortUtf8ProbeTest#korean32Bytes
#[test]
fn korean32_bytes() {
    assert_utf8("대한민국은 동아시아의 한반도 남부에 위치한 민주공화국이다.");
}
