// SPDX-License-Identifier: Apache-2.0

//! Port of `ZipDetectionTest`.

mod common;

use std::io::Read;

use common::*;
use tika_core::detect::Detector;
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::parser::ParseContext;
use tika_parser_zip_commons::{DefaultZipContainerDetector, StreamingZipContainerDetector};

// Java: ZipDetectionTest#testKMZDetection
#[test]
fn test_kmz_detection() {
    let metadata_list = get_recursive_metadata("testKMZ.kmz");
    assert_eq!(
        Some("application/vnd.google-earth.kmz"),
        content_type(&metadata_list[0])
    );
}

// Java: ZipDetectionTest#testJARDetection
#[test]
fn test_jar_detection() {
    let metadata_list = get_recursive_metadata("testJAR.jar");
    assert_eq!(
        Some("application/java-archive"),
        content_type(&metadata_list[0])
    );
}

/// `TikaInputStream.get(getStream(name))`: a stream, not a file.
fn stream_of(name: &str) -> TikaInputStream {
    let bytes = std::fs::read(test_document(name)).unwrap();
    TikaInputStream::get(tika_core::java::io::ByteArrayInputStream::new(bytes))
}

// Java: ZipDetectionTest#testTikaInputStreamDetection
#[test]
fn test_tika_input_stream_detection() {
    // the digest comparison is a comparison of the bytes
    let expected = std::fs::read(test_document("testJAR.jar")).unwrap();
    let detector = DefaultZipContainerDetector::new();
    let mut tis = stream_of("testJAR.jar");
    let mt = detector
        .detect(Some(&mut tis), &mut Metadata::new(), &ParseContext::new())
        .unwrap();
    assert_eq!("application/java-archive", mt.to_string());
    tis.rewind().unwrap();
    let mut actual = Vec::new();
    tis.read_to_end(&mut actual).unwrap();
    assert_eq!(expected, actual);
}

// Java: ZipDetectionTest#testStreamingDetector
#[test]
fn test_streaming_detector() {
    let detector = StreamingZipContainerDetector::new();
    let mut tis = stream_of("testJAR.jar");
    let mt = detector
        .detect(Some(&mut tis), &mut Metadata::new(), &ParseContext::new())
        .unwrap();
    assert_eq!("application/java-archive", mt.to_string());
}
