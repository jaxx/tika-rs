// SPDX-License-Identifier: Apache-2.0

//! The archive streams through `ArchiveStreamFactory`.

use std::io::{Cursor, Read};
use std::path::Path;

use tika_commons_compress::archivers::{ArchiveStreamFactory, names};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
}

#[test]
fn ar_entries() {
    let bytes = fixture("testARofText.ar");
    let mut ais = ArchiveStreamFactory::default()
        .create_archive_input_stream_detecting(&bytes.clone(), Cursor::new(bytes))
        .unwrap();
    assert_eq!(names::AR, ais.name());
    let entry = ais.get_next_entry().unwrap().unwrap();
    assert_eq!("testTXT.txt", entry.get_name());
    assert!(!entry.is_directory());
    let mut data = Vec::new();
    ais.read_to_end(&mut data).unwrap();
    assert_eq!(entry.get_size(), data.len() as i64);
    assert!(ais.get_next_entry().unwrap().is_none());
}

/// A new-ASCII cpio of `(name, mode, data)`.
fn cpio(entries: &[(&str, u32, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, mode, data) in entries.iter().chain([("TRAILER!!!", 0, &[][..])].iter()) {
        out.extend_from_slice(
            format!(
                "070701{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}",
                1, mode, 0, 0, 1, 1_000_000_000u32, data.len(), 0, 0, 0, 0, name.len() + 1, 0
            )
            .as_bytes(),
        );
        out.extend_from_slice(name.as_bytes());
        out.push(0);
        out.resize(out.len().div_ceil(4) * 4, 0);
        out.extend_from_slice(data);
        out.resize(out.len().div_ceil(4) * 4, 0);
    }
    out
}

#[test]
fn cpio_entries() {
    let bytes = cpio(&[("dir", 0o040755, b""), ("dir/a.txt", 0o100644, b"hello")]);
    let mut ais = ArchiveStreamFactory::default()
        .create_archive_input_stream_detecting(&bytes.clone(), Cursor::new(bytes))
        .unwrap();
    assert_eq!(names::CPIO, ais.name());
    let dir = ais.get_next_entry().unwrap().unwrap();
    assert!(dir.is_directory());
    let a = ais.get_next_entry().unwrap().unwrap();
    assert_eq!("dir/a.txt", a.get_name());
    assert_eq!(Some(1_000_000_000_000), a.get_last_modified_date());
    let mut data = Vec::new();
    ais.read_to_end(&mut data).unwrap();
    assert_eq!(b"hello", data.as_slice());
    assert!(ais.get_next_entry().unwrap().is_none());
}

#[test]
fn unported_formats() {
    let factory = ArchiveStreamFactory::default();
    for name in [names::ARJ, names::DUMP, names::SEVEN_Z] {
        assert!(
            factory
                .create_archive_input_stream(name, Cursor::new(Vec::new()))
                .is_err(),
            "{name}"
        );
    }
}
