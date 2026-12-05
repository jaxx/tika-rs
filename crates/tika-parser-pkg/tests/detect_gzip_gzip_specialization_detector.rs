// SPDX-License-Identifier: Apache-2.0

//! `org.apache.tika.detect.gzip.GZipSpecializationDetector` (no Java
//! test; its golden parity is the webarchive corpus in tika-cli).

use std::io::Write;

use tika_core::detect::Detector;
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::mime::{MediaType, OCTET_STREAM};
use tika_core::parser::ParseContext;
use tika_parser_pkg::GZipSpecializationDetector;

fn gzip(content: &[u8]) -> Vec<u8> {
    let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    out.write_all(content).unwrap();
    out.finish().unwrap()
}

fn detect(bytes: Vec<u8>) -> MediaType {
    let mut tis = TikaInputStream::from_bytes(bytes.clone());
    let detected = GZipSpecializationDetector
        .detect(Some(&mut tis), &mut Metadata::new(), &ParseContext::new())
        .unwrap();
    // the stream is left where it was
    let mut start = vec![0u8; bytes.len().min(2)];
    tis.peek(&mut start).unwrap();
    assert_eq!(&bytes[..start.len()], start.as_slice());
    detected
}

#[test]
fn specializations() {
    assert_eq!(
        GZipSpecializationDetector::warc_gz(),
        detect(gzip(b"WARC/1.0\r\nWARC-Type: warcinfo\r\n"))
    );
    assert_eq!(
        GZipSpecializationDetector::arc_gz(),
        detect(gzip(b"filedesc://IAH-20080430204825.arc 0.0.0.0"))
    );
    assert_eq!(
        GZipSpecializationDetector::blender(),
        detect(gzip(b"BLENDER-v279"))
    );
    assert_eq!(GZipSpecializationDetector::gz(), detect(gzip(b"hello")));
}

#[test]
fn truncated_stream_still_detected() {
    // only the first 1024 bytes are inflated: incompressible content after
    // the prefix makes the member longer than that
    let mut content = b"WARC/1.0\r\n".to_vec();
    let mut x: u32 = 1;
    content.extend((0..8192).map(|_| {
        x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (x >> 16) as u8
    }));
    let gz = gzip(&content);
    assert!(gz.len() > 1024);
    assert_eq!(GZipSpecializationDetector::warc_gz(), detect(gz));
}

#[test]
fn not_gzip() {
    assert_eq!(*OCTET_STREAM, detect(b"WARC/1.0".to_vec()));
    assert_eq!(*OCTET_STREAM, detect(Vec::new()));
    assert_eq!(
        *OCTET_STREAM,
        GZipSpecializationDetector
            .detect(None, &mut Metadata::new(), &ParseContext::new())
            .unwrap()
    );
}
