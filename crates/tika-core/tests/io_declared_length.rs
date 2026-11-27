// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/io/DeclaredLengthTest.java`.

mod common;

use common::TempDir;
use tika_core::io::{TemporaryResources, TikaInputStream};
use tika_core::java::io::ByteArrayInputStream;
use tika_core::metadata::{Metadata, http_headers};

const DATA: &[u8] = b"0123456789";

fn declaring(len: &str) -> Metadata {
    let mut m = Metadata::new();
    m.set(&http_headers::CONTENT_LENGTH, len);
    m
}

// Java: DeclaredLengthTest#testStreamHonorsDeclaredLength
#[test]
fn test_stream_honors_declared_length() {
    let metadata = declaring("7");
    let mut tis = TikaInputStream::from_stream(
        ByteArrayInputStream::new(DATA),
        Some(TemporaryResources::new()),
        Some(&metadata),
    );
    assert!(tis.has_length());
    assert!(
        !tis.has_reliable_length(),
        "declared length is a hint, not ground truth"
    );
    // declared value served without forcing a spool
    assert_eq!(7, tis.get_length().unwrap());
    assert!(!tis.has_file());
}

// Java: DeclaredLengthTest#testSpoolMeasuresOverDeclaredLength
#[test]
fn test_spool_measures_over_declared_length() {
    let metadata = declaring("7");
    let mut tis = TikaInputStream::from_stream(
        ByteArrayInputStream::new(DATA),
        Some(TemporaryResources::new()),
        Some(&metadata),
    );
    tis.get_path().unwrap();
    assert!(tis.has_reliable_length());
    assert_eq!(
        DATA.len() as i64,
        tis.get_length().unwrap(),
        "spooled size wins over the lying hint"
    );
}

// Java: DeclaredLengthTest#testStreamWithNoDeclaredLengthStillSpoolsToMeasure
#[test]
fn test_stream_with_no_declared_length_still_spools_to_measure() {
    let mut tis = TikaInputStream::from_stream(
        ByteArrayInputStream::new(DATA),
        Some(TemporaryResources::new()),
        Some(&Metadata::new()),
    );
    assert!(!tis.has_length());
    assert_eq!(DATA.len() as i64, tis.get_length().unwrap());
    assert!(tis.has_reliable_length());
}

// Java: DeclaredLengthTest#testByteArrayAndFileAreReliable
#[test]
fn test_byte_array_and_file_are_reliable() {
    let mut tis = TikaInputStream::from_bytes(b"abc".to_vec());
    assert!(tis.has_reliable_length());
    assert_eq!(3, tis.get_length().unwrap());
    let dir = TempDir::new();
    let f = dir.path().join("len.bin");
    std::fs::write(&f, b"abcd").unwrap();
    let mut tis = TikaInputStream::from_path(&f).unwrap();
    assert!(tis.has_reliable_length());
    assert_eq!(4, tis.get_length().unwrap());
}

// Java: DeclaredLengthTest#testReopenableDeclaredLengthNotReliableUntilSpool
#[test]
fn test_reopenable_declared_length_not_reliable_until_spool() {
    let metadata = declaring("3");
    let mut tis = TikaInputStream::from_opener(
        || Ok(ByteArrayInputStream::new(DATA)),
        Some(TemporaryResources::new()),
        Some(&metadata),
    );
    assert!(tis.has_length());
    assert!(!tis.has_reliable_length());
    assert_eq!(3, tis.get_length().unwrap());
    tis.get_path().unwrap();
    assert!(tis.has_reliable_length());
    assert_eq!(DATA.len() as i64, tis.get_length().unwrap());
}
