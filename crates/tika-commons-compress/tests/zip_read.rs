// SPDX-License-Identifier: Apache-2.0

//! Round trips through the ported zip readers, over archives written with
//! the `zip` crate.

use std::io::{Cursor, Read, Write};

use tika_commons_compress::archivers::zip::{ZipArchiveInputStream, ZipFile};
use zip::CompressionMethod;
use zip::write::{SimpleFileOptions, ZipWriter};

fn build(entries: &[(&str, &[u8], CompressionMethod)]) -> Vec<u8> {
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data, method) in entries {
        if name.ends_with('/') {
            w.add_directory(name.trim_end_matches('/'), SimpleFileOptions::default())
                .unwrap();
        } else {
            w.start_file(
                *name,
                SimpleFileOptions::default().compression_method(*method),
            )
            .unwrap();
            w.write_all(data).unwrap();
        }
    }
    w.finish().unwrap().into_inner()
}

fn sample() -> Vec<u8> {
    let big: Vec<u8> = (0..20000u32)
        .flat_map(|i| (i % 251).to_le_bytes())
        .collect();
    build(&[
        (
            "mimetype",
            b"application/vnd.oasis.opendocument.text",
            CompressionMethod::Stored,
        ),
        ("dir/", b"", CompressionMethod::Stored),
        (
            "dir/a.txt",
            b"hello hello hello hello",
            CompressionMethod::Deflated,
        ),
        ("big.bin", &big, CompressionMethod::Deflated),
        ("z\u{e9}.txt", b"unicode", CompressionMethod::Deflated),
    ])
}

#[test]
fn zip_file_reads_entries_and_data() {
    let data = sample();
    let zf = ZipFile::open(Cursor::new(data)).unwrap();
    let names: Vec<&str> = zf.get_entries().iter().map(|e| e.get_name()).collect();
    assert_eq!(
        names,
        ["mimetype", "dir/", "dir/a.txt", "big.bin", "z\u{e9}.txt"]
    );
    assert!(zf.get_entry("dir/").unwrap().is_directory());
    let mut s = String::new();
    let e = zf.get_entry("mimetype").unwrap();
    zf.get_input_stream(e)
        .unwrap()
        .read_to_string(&mut s)
        .unwrap();
    assert_eq!(s, "application/vnd.oasis.opendocument.text");
    let mut v = Vec::new();
    let e = zf.get_entry("big.bin").unwrap();
    zf.get_input_stream(e).unwrap().read_to_end(&mut v).unwrap();
    assert_eq!(v.len(), 80000);
    assert_eq!(&v[..8], &[0, 0, 0, 0, 1, 0, 0, 0]);
    assert_eq!(zf.get_first_local_file_header_offset(), 0);
    let physical: Vec<&str> = zf
        .get_entries_in_physical_order()
        .iter()
        .map(|e| e.get_name())
        .collect();
    assert_eq!(physical[0], "mimetype");
}

#[test]
fn zip_file_skips_a_preamble() {
    let mut data = b"#!/bin/sh\nexit 0\n".to_vec();
    data.extend(sample());
    let zf = ZipFile::open(Cursor::new(data)).unwrap();
    assert_eq!(zf.get_first_local_file_header_offset(), 17);
    let mut s = String::new();
    let e = zf.get_entry("dir/a.txt").unwrap();
    zf.get_input_stream(e)
        .unwrap()
        .read_to_string(&mut s)
        .unwrap();
    assert_eq!(s, "hello hello hello hello");
}

#[test]
fn zip_file_rejects_non_zip_and_truncated() {
    assert!(ZipFile::open(Cursor::new(b"not a zip at all".to_vec())).is_err());
    let data = sample();
    assert!(ZipFile::open(Cursor::new(data[..data.len() / 2].to_vec())).is_err());
}

#[test]
fn stream_reads_entries_in_order_with_data() {
    let data = sample();
    let mut zis = ZipArchiveInputStream::new(Cursor::new(data), true, false);
    let mut seen = Vec::new();
    while let Some(e) = zis.get_next_entry().unwrap() {
        let mut v = Vec::new();
        zis.read_to_end(&mut v).unwrap();
        seen.push((e.get_name().to_string(), v.len()));
    }
    assert_eq!(
        seen,
        [
            ("mimetype".to_string(), 39),
            ("dir/".to_string(), 0),
            ("dir/a.txt".to_string(), 23),
            ("big.bin".to_string(), 80000),
            ("z\u{e9}.txt".to_string(), 7),
        ]
    );
}

#[test]
fn stream_skips_unread_entries() {
    let data = sample();
    let mut zis = ZipArchiveInputStream::new(Cursor::new(data), true, false);
    let mut names = Vec::new();
    while let Some(e) = zis.get_next_entry().unwrap() {
        names.push(e.get_name().to_string());
    }
    assert_eq!(names.len(), 5);
}

#[test]
fn stream_of_truncated_archive_errors_or_ends() {
    let data = sample();
    let cut = data[..200].to_vec();
    let mut zis = ZipArchiveInputStream::new(Cursor::new(cut), true, false);
    let mut failed = false;
    loop {
        match zis.get_next_entry() {
            Ok(Some(_)) => {
                let mut v = Vec::new();
                if zis.read_to_end(&mut v).is_err() {
                    failed = true;
                    break;
                }
            }
            Ok(None) => break,
            Err(_) => {
                failed = true;
                break;
            }
        }
    }
    assert!(failed);
}

#[test]
fn stream_of_garbage_is_an_error() {
    let mut zis = ZipArchiveInputStream::new(Cursor::new(vec![7u8; 5000]), true, false);
    assert!(zis.get_next_entry().is_err());
}

#[test]
fn archive_and_compressor_detection() {
    use tika_commons_compress::{archivers, compressors};
    assert_eq!(archivers::detect(&sample()[..512]).unwrap(), "zip");
    assert!(archivers::detect(b"plain text").is_err());
    assert_eq!(
        compressors::detect(&[0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0]).unwrap(),
        "gz"
    );
    assert_eq!(compressors::detect(b"BZh91AY&SY\0\0").unwrap(), "bzip2");
}

fn build_streamed(method: CompressionMethod) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut w = ZipWriter::new_stream(&mut out);
        w.start_file(
            "a.txt",
            SimpleFileOptions::default().compression_method(method),
        )
        .unwrap();
        w.write_all(b"streamed data, streamed data").unwrap();
        w.start_file(
            "b.txt",
            SimpleFileOptions::default().compression_method(method),
        )
        .unwrap();
        w.write_all(b"second").unwrap();
        w.finish().unwrap();
    }
    out
}

#[test]
fn stream_stored_entry_with_data_descriptor_needs_allow_stored() {
    use tika_commons_compress::archivers::zip::{Feature, unsupported_feature};
    let data = build_streamed(CompressionMethod::Stored);
    let mut zis = ZipArchiveInputStream::new(Cursor::new(data.clone()), true, false);
    zis.get_next_entry().unwrap().unwrap();
    let mut v = Vec::new();
    let err = zis.read_to_end(&mut v).unwrap_err();
    assert_eq!(unsupported_feature(&err), Some(Feature::DataDescriptor));

    let mut zis = ZipArchiveInputStream::new(Cursor::new(data), true, true);
    let mut got = Vec::new();
    while let Some(e) = zis.get_next_entry().unwrap() {
        let mut s = String::new();
        zis.read_to_string(&mut s).unwrap();
        got.push((e.get_name().to_string(), s));
    }
    assert_eq!(
        got,
        [
            (
                "a.txt".to_string(),
                "streamed data, streamed data".to_string()
            ),
            ("b.txt".to_string(), "second".to_string()),
        ]
    );
}

#[test]
fn stream_deflated_entries_with_data_descriptor() {
    let data = build_streamed(CompressionMethod::Deflated);
    let mut zis = ZipArchiveInputStream::new(Cursor::new(data), true, false);
    let mut got = Vec::new();
    while let Some(e) = zis.get_next_entry().unwrap() {
        let mut s = String::new();
        zis.read_to_string(&mut s).unwrap();
        got.push((e.get_name().to_string(), s));
    }
    assert_eq!(got[1], ("b.txt".to_string(), "second".to_string()));
}

#[test]
fn output_stream_round_trips_through_both_readers() {
    use tika_commons_compress::archivers::zip::ZipArchiveOutputStream;
    let mut out = ZipArchiveOutputStream::new(Vec::new());
    for (name, data) in [
        ("a.txt", &b"alpha"[..]),
        ("a.txt", b"duplicate"),
        ("d/b\u{e9}.bin", &[7u8; 50000]),
    ] {
        out.put_archive_entry(name).unwrap();
        out.write_all(data).unwrap();
        out.close_archive_entry().unwrap();
    }
    out.finish().unwrap();
    let bytes = std::mem::take(out.get_mut());
    let zf = ZipFile::open(Cursor::new(bytes.clone())).unwrap();
    assert_eq!(zf.get_entries().len(), 3);
    assert_eq!(zf.get_entries_named("a.txt").len(), 2);
    let mut v = Vec::new();
    let e = zf.get_entry("d/b\u{e9}.bin").unwrap();
    zf.get_input_stream(e).unwrap().read_to_end(&mut v).unwrap();
    assert_eq!(v, vec![7u8; 50000]);
    let mut zis = ZipArchiveInputStream::new(Cursor::new(bytes), false, false);
    let mut n = 0;
    while zis.get_next_entry().unwrap().is_some() {
        let mut v = Vec::new();
        zis.read_to_end(&mut v).unwrap();
        n += 1;
    }
    assert_eq!(n, 3);
}
