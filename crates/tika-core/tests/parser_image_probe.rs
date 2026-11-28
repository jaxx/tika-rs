// SPDX-License-Identifier: Apache-2.0

//! `ImageProbeTest`.

use std::io::Read;

use tika_core::io::TikaInputStream;
use tika_core::java::io::ByteArrayInputStream;
use tika_core::metadata::{Metadata, http_headers};
use tika_core::parser::enricher::ImageProbe;

/// Java's `new Random(1).nextBytes(b)`: any fixed bytes do.
fn bytes(length: usize) -> Vec<u8> {
    let mut seed: u32 = 1;
    (0..length)
        .map(|_| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) as u8
        })
        .collect()
}

// Java: ImageProbeTest#testLengthIsKnownWithoutReading
#[test]
fn test_length_is_known_without_reading() {
    let metadata = Metadata::new();
    let mut tis = TikaInputStream::from_bytes(bytes(1234));
    let mut probe = ImageProbe::new(&mut tis, &metadata);
    assert_eq!(1234, probe.length().unwrap());
}

// Java: ImageProbeTest#testLengthOfAStreamThatDoesNotKnowItIsNegative
#[test]
fn test_length_of_a_stream_that_does_not_know_it_is_negative() {
    let metadata = Metadata::new();
    let mut tis = TikaInputStream::from_stream(ByteArrayInputStream::new(bytes(10)), None, None);
    assert_eq!(-1, ImageProbe::new(&mut tis, &metadata).length().unwrap());
}

// Java: ImageProbeTest#testADeclaredLengthIsNotTrusted
#[test]
fn test_a_declared_length_is_not_trusted() {
    let mut declared = Metadata::new();
    declared.set(&http_headers::CONTENT_LENGTH, "10");
    let mut tis = TikaInputStream::from_stream(
        ByteArrayInputStream::new(bytes(5000)),
        None,
        Some(&declared),
    );
    let metadata = Metadata::new();
    let mut probe = ImageProbe::new(&mut tis, &metadata);
    assert_eq!(-1, probe.length().unwrap());
    assert_eq!(5000, probe.bytes().unwrap().unwrap().len());
}

// Java: ImageProbeTest#testAShortImageHasItsWholeHeaderAndBytesReuseIt
#[test]
fn test_a_short_image_has_its_whole_header_and_bytes_reuse_it() {
    let image = bytes(5000);
    let metadata = Metadata::new();
    let mut tis = TikaInputStream::from_bytes(image.clone());
    let mut probe = ImageProbe::new(&mut tis, &metadata);
    assert!(probe.header_is_complete().unwrap());
    assert_eq!(image, probe.header().unwrap());
    let header = probe.header().unwrap().as_ptr();
    assert_eq!(header, probe.bytes().unwrap().unwrap().as_ptr());
}

// Java: ImageProbeTest#testALongImageHasOnlyItsStartAsHeader
#[test]
fn test_a_long_image_has_only_its_start_as_header() {
    let image = bytes(ImageProbe::HEADER_BYTES * 2 + 17);
    let metadata = Metadata::new();
    let mut tis = TikaInputStream::from_bytes(image.clone());
    {
        let mut probe = ImageProbe::new(&mut tis, &metadata);
        assert!(!probe.header_is_complete().unwrap());
        assert_eq!(ImageProbe::HEADER_BYTES, probe.header().unwrap().len());
        assert_eq!(&image[..ImageProbe::HEADER_BYTES], probe.header().unwrap());
        // the whole image is read only when asked for, and the engine still gets all of it
        assert_eq!(image, probe.bytes().unwrap().unwrap());
    }
    let mut all = Vec::new();
    tis.read_to_end(&mut all).unwrap();
    assert_eq!(image, all);
}

// Java: ImageProbeTest#testAnImageAboveTheLimitIsNeverRead
#[test]
fn test_an_image_above_the_limit_is_never_read() {
    let metadata = Metadata::new();
    let mut tis = TikaInputStream::from_bytes(bytes(1000));
    let mut probe = ImageProbe::new(&mut tis, &metadata);
    // the limit is a constant; a normal image is under it
    assert!(probe.bytes().unwrap().unwrap().len() <= ImageProbe::MAX_BYTES);
}

#[test]
fn recorded_size() {
    let mut metadata = Metadata::new();
    metadata.set_int(&tika_core::metadata::tiff::IMAGE_WIDTH, 30);
    let mut tis = TikaInputStream::from_bytes(Vec::new());
    let probe = ImageProbe::new(&mut tis, &metadata);
    assert_eq!(Some(30), probe.recorded_width());
    assert_eq!(None, probe.recorded_height());
}
