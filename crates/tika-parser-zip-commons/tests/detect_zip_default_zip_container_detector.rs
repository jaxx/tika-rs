// SPDX-License-Identifier: Apache-2.0

//! `DefaultZipContainerDetector` paths the Java tests do not cover: the
//! prefix formats, the streaming fallback, the data descriptor hint, the
//! salvage when a parse follows, and content truncated for detection.

mod common;

use std::io::Write;
use std::sync::Arc;

use common::*;
use tika_commons_compress::archivers::zip::{ZipArchiveOutputStream, ZipFile};
use tika_core::detect::Detector;
use tika_core::detect::detect_helper;
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, zip as zip_keys};
use tika_core::parser::{ParseContext, ParsingIntent};
use tika_parser_zip_commons::DefaultZipContainerDetector;

fn detect_with(
    bytes: Vec<u8>,
    metadata: &mut Metadata,
    context: &ParseContext,
) -> (String, TikaInputStream) {
    let mut tis = TikaInputStream::from_bytes(bytes);
    let mt = DefaultZipContainerDetector::new()
        .detect(Some(&mut tis), metadata, context)
        .unwrap();
    (mt.to_string(), tis)
}

fn odt() -> Vec<u8> {
    zip_of(&[
        ("mimetype", b"application/vnd.oasis.opendocument.text", true),
        ("content.xml", b"<office:document-content/>", false),
        ("META-INF/manifest.xml", b"<manifest/>", false),
    ])
}

/// A zip streamed with data descriptors (`ZipArchiveOutputStream` on a
/// stream), never finished: no central directory.
fn streamed_without_central_directory(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = ZipArchiveOutputStream::new(Vec::new());
    for (name, data) in entries {
        out.put_archive_entry(name).unwrap();
        out.write_all(data).unwrap();
        out.close_archive_entry().unwrap();
    }
    std::mem::take(out.get_mut())
}

#[test]
fn non_zip_formats_from_the_prefix() {
    let ctx = ParseContext::new();
    let mut tiff = b"II\x2a\0".to_vec();
    tiff.extend([0u8; 100]);
    assert_eq!(
        "image/tiff",
        detect_with(tiff, &mut Metadata::new(), &ctx).0
    );
    let gz = vec![
        0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    assert_eq!(
        "application/gzip",
        detect_with(gz, &mut Metadata::new(), &ctx).0
    );
    assert_eq!(
        "application/octet-stream",
        detect_with(b"hello world".to_vec(), &mut Metadata::new(), &ctx).0
    );
    assert_eq!(
        "application/octet-stream",
        detect_with(Vec::new(), &mut Metadata::new(), &ctx).0
    );
    let mut ar = b"!<arch>\n".to_vec();
    ar.extend(b"debian-binary   1342943816  0     0     100644  4         `\n2.0\n");
    assert_eq!(
        "application/x-archive",
        detect_with(ar, &mut Metadata::new(), &ctx).0
    );
}

#[test]
fn zip_file_is_left_as_the_open_container() {
    let mut metadata = Metadata::new();
    let (mt, tis) = detect_with(odt(), &mut metadata, &ParseContext::new());
    assert_eq!("application/vnd.oasis.opendocument.text", mt);
    assert_eq!(
        Some("true"),
        metadata.get(&zip_keys::DETECTOR_ZIPFILE_OPENED)
    );
    let zip_file = tis
        .open_container::<Arc<ZipFile>>()
        .expect("open container");
    assert!(zip_file.get_entry("content.xml").is_some());
}

#[test]
fn broken_zip_is_streamed_without_a_parse() {
    let bytes = streamed_without_central_directory(&[("install.rdf", b"<RDF/>")]);
    let mut metadata = Metadata::new();
    let (mt, tis) = detect_with(bytes, &mut metadata, &ParseContext::new());
    assert_eq!("application/x-xpinstall", mt);
    assert_eq!(
        Some("false"),
        metadata.get(&zip_keys::DETECTOR_ZIPFILE_OPENED)
    );
    assert_eq!(None, metadata.get(&zip_keys::SALVAGED));
    assert!(tis.get_open_container().is_none());
}

#[test]
fn stored_entry_with_data_descriptor_sets_the_hint() {
    // a stored entry streamed with a data descriptor, no central directory
    let mut w = ::zip::ZipWriter::new_stream(Vec::new());
    let opts = ::zip::write::SimpleFileOptions::default()
        .compression_method(::zip::CompressionMethod::Stored);
    w.start_file("readme.txt", opts).unwrap();
    w.write_all(b"plain").unwrap();
    w.start_file("datapackage.json", opts).unwrap();
    w.write_all(b"{}").unwrap();
    let mut bytes = w.finish().unwrap().into_inner();
    let cd = bytes
        .windows(4)
        .position(|win| win == b"PK\x01\x02")
        .unwrap();
    bytes.truncate(cd);
    let mut metadata = Metadata::new();
    let (mt, _) = detect_with(bytes, &mut metadata, &ParseContext::new());
    assert_eq!("application/x-vnd.datapackage+zip", mt);
    assert_eq!(
        Some("true"),
        metadata.get(&zip_keys::DETECTOR_DATA_DESCRIPTOR_REQUIRED)
    );
}

#[test]
fn broken_zip_is_salvaged_when_a_parse_follows() {
    let bytes = streamed_without_central_directory(&[
        (
            "mimetype",
            b"application/vnd.oasis.opendocument.spreadsheet",
        ),
        ("content.xml", b"<x/>"),
    ]);
    let mut context = ParseContext::new();
    context.set(Some(ParsingIntent::WillParse));
    let mut metadata = Metadata::new();
    let (mt, tis) = detect_with(bytes, &mut metadata, &context);
    assert_eq!("application/vnd.oasis.opendocument.spreadsheet", mt);
    assert_eq!(
        Some("true"),
        metadata.get(&zip_keys::DETECTOR_ZIPFILE_OPENED)
    );
    assert_eq!(Some("true"), metadata.get(&zip_keys::SALVAGED));
    let zip_file = tis
        .open_container::<Arc<ZipFile>>()
        .expect("salvaged zip kept");
    assert_eq!(2, zip_file.get_entries().len());
}

#[test]
fn content_truncated_for_detection_is_streamed() {
    let mut big = vec![0u8; 5000];
    big.iter_mut()
        .enumerate()
        .for_each(|(i, b)| *b = (i * 7919 % 251) as u8);
    let whole = zip_of(&[
        ("META-INF/MANIFEST.MF", b"Manifest-Version: 1.0\n", false),
        ("a.bin", &big, true),
    ]);
    let mut metadata = Metadata::new();
    let mut tis =
        detect_helper::get_stream_for_detection_only(&mut whole.as_slice(), 2000, &mut metadata)
            .unwrap();
    assert!(detect_helper::is_content_truncated_for_detection(&metadata));
    let mt = DefaultZipContainerDetector::new()
        .detect(Some(&mut tis), &mut metadata, &ParseContext::new())
        .unwrap();
    assert_eq!("application/java-archive", mt.to_string());
    assert_eq!(None, metadata.get(&zip_keys::DETECTOR_ZIPFILE_OPENED));
    // reset to where it was
    let mut first = [0u8; 2];
    std::io::Read::read_exact(&mut tis, &mut first).unwrap();
    assert_eq!(b"PK", &first);
}
