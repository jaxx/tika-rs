// SPDX-License-Identifier: Apache-2.0

//! Java: `org.apache.tika.parser.pkg.PackageMultiEntryTest`. Every entry
//! of a multi-entry archive must be parsed; the per-entry stream must not
//! close the archive. `testZip` waits on `ZipParser`.

mod common;

use tika_core::metadata::{http_headers, tika_core_properties as tcp};
use tika_core::parser::ParseContext;

const NAMES: [&str; 3] = ["a.txt", "b.txt", "c.txt"];

fn body(name: &str) -> Vec<u8> {
    format!("entry {name} body\n").repeat(64).into_bytes()
}

/// The module's test classpath has no text parser, so entries are
/// checked by name and declared size rather than by content.
fn assert_all_entries(ext: &str, write: fn(&common::archives::Entries<'_>) -> Vec<u8>) {
    let bodies: Vec<Vec<u8>> = NAMES.iter().map(|n| body(n)).collect();
    let entries: Vec<(&str, &[u8])> = NAMES
        .iter()
        .zip(&bodies)
        .map(|(n, b)| (*n, b.as_slice()))
        .collect();
    let p = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("multi.{ext}"));
    std::fs::write(&p, write(&entries)).unwrap();
    let list = common::get_recursive_metadata_path(&p, ParseContext::new());
    assert_eq!(
        NAMES.len() + 1,
        list.len(),
        "{ext}: container + one per entry"
    );
    assert_eq!(None, list[0].get(&tcp::EMBEDDED_EXCEPTION), "{ext}");
    for (i, name) in NAMES.iter().enumerate() {
        let m = &list[i + 1];
        assert_eq!(Some(*name), m.get(&tcp::RESOURCE_NAME_KEY), "{ext}");
        assert_eq!(
            Some(body(name).len().to_string().as_str()),
            m.get(&http_headers::CONTENT_LENGTH),
            "{ext}: declared size of {name}"
        );
    }
}

// Java: PackageMultiEntryTest#testCpio
#[test]
fn test_cpio() {
    assert_all_entries("cpio", common::archives::cpio);
}

// Java: PackageMultiEntryTest#testAr
#[test]
fn test_ar() {
    assert_all_entries("ar", common::archives::ar);
}

// Java: PackageMultiEntryTest#testTar
#[test]
fn test_tar() {
    assert_all_entries("tar", common::archives::tar);
}
