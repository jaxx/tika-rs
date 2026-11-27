// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/io/PlaceholderStreamTest.java`.

use tika_core::io::TikaInputStream;
use tika_core::java::io::InputStream;

// Java: PlaceholderStreamTest#testPlaceholderDeclaresNoLength
#[test]
fn test_placeholder_declares_no_length() {
    let mut tis = TikaInputStream::placeholder();
    assert!(!tis.has_length(), "a placeholder's size describes nothing");
    assert_eq!(None, tis.read_byte().unwrap(), "placeholder is empty");
}

// Java: PlaceholderStreamTest#testGenuinelyEmptyStreamStillDeclaresZero
#[test]
fn test_genuinely_empty_stream_still_declares_zero() {
    let mut tis = TikaInputStream::from_bytes(Vec::new());
    assert!(tis.has_length());
    assert_eq!(0, tis.get_length().unwrap());
}

// Java: PlaceholderStreamTest#testSpoolingKeepsLengthUnknown
#[test]
fn test_spooling_keeps_length_unknown() {
    let mut tis = TikaInputStream::placeholder();
    assert_eq!(0, std::fs::metadata(tis.get_path().unwrap()).unwrap().len());
    assert!(!tis.has_length());
}

// Java: PlaceholderStreamTest#testMeasuringCostsNoTempFile
#[test]
fn test_measuring_costs_no_temp_file() {
    let mut tis = TikaInputStream::placeholder();
    assert_eq!(-1, tis.get_length().unwrap());
    assert!(!tis.has_file());
}
