// SPDX-License-Identifier: Apache-2.0

//! Java: `org.apache.tika.parser.pkg.GzipParserTest`.

mod common;

use std::io::Write;

use tika_core::metadata::{file_system, tika_core_properties as tcp};
use tika_core::parser::ParseContext;

/// A gzip of "hello" named `a.txt` with the header MTIME `mtime`, and the
/// entry's `fs:modified`.
fn entry_modified(mtime: u32) -> Option<String> {
    let gz = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("mtime-{mtime}.gz"));
    let mut out = flate2::GzBuilder::new()
        .filename("a.txt")
        .mtime(mtime)
        .write(Vec::new(), flate2::Compression::default());
    out.write_all(b"hello").unwrap();
    std::fs::write(&gz, out.finish().unwrap()).unwrap();
    let list = common::get_recursive_metadata_path(&gz, ParseContext::new());
    assert_eq!(None, list[1].get(&tcp::MODIFIED));
    list[1].get(&file_system::MODIFIED).map(str::to_string)
}

// Java: GzipParserTest#testHeaderMtimeIsFileSystemModified
#[test]
fn test_header_mtime_is_file_system_modified() {
    // 2012-02-20T16:44:22Z
    assert_eq!(
        Some("2012-02-20T16:44:22Z"),
        entry_modified(1_329_756_262).as_deref()
    );
    assert_eq!(None, entry_modified(0)); // MTIME 0: no timestamp
}

// Java: GzipParserTest#testEmbedded
#[test]
fn test_embedded() {
    let metadata_list = common::get_recursive_metadata("test-documents.tgz");
    // Container plus embedded tar contents
    assert!(metadata_list.len() > 1);
    // Embedded documents should have path through the tar file
    let embedded_path = metadata_list[1].get(&tcp::EMBEDDED_RESOURCE_PATH).unwrap();
    assert!(
        embedded_path.contains("test-documents.tar"),
        "{embedded_path}"
    );
}

// Java: GzipParserTest#testGzipInternalFileName
#[test]
fn test_gzip_internal_file_name() {
    let metadata_list = common::get_recursive_metadata("bob.gz");
    assert_eq!(2, metadata_list.len());
    let m1 = &metadata_list[1];
    assert_eq!(Some("alice.txt"), m1.get(&tcp::RESOURCE_NAME_KEY));
    assert_eq!(Some("alice.txt"), m1.get(&tcp::INTERNAL_PATH));
}
