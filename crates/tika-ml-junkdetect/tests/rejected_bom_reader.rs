// SPDX-License-Identifier: Apache-2.0

//! Port of `RejectedBomReaderTest`: the reader drops a BOM whether or not
//! the detectors honored it.

mod common;

use common::{default_detector, get_bytes};
use tika_core::detect::AutoDetectReader;
use tika_core::io::TikaInputStream;
use tika_core::java::io::Reader;
use tika_core::metadata::Metadata;

const TEXT: &str = "Café au lait, crème brûlée et gâteau à la française. ";

/// The text after a UTF-8 BOM, read; `expected` is the charset the reader
/// must report, `None` for anything but UTF-8.
fn read(body: &[u8], expected: Option<&str>) -> String {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(body);
    let mut tis = TikaInputStream::from_bytes(bytes);
    let detector = default_detector();
    let mut reader = AutoDetectReader::new(&mut tis, &mut Metadata::new(), &detector).unwrap();
    match expected {
        Some(name) => assert_eq!(name, reader.get_charset().name()),
        None => assert_ne!("UTF-8", reader.get_charset().name()),
    }
    reader.read_to_string().unwrap()
}

// Java: RejectedBomReaderTest#rejectedUtf8BomIsDropped
#[test]
fn rejected_utf8_bom_is_dropped() {
    let text = read(&get_bytes(&TEXT.repeat(5), "ISO-8859-1"), None);
    assert!(text.starts_with("Caf"), "{text}");
}

// Java: RejectedBomReaderTest#honoredUtf8BomIsDropped
#[test]
fn honored_utf8_bom_is_dropped() {
    let text = read(TEXT.repeat(5).as_bytes(), Some("UTF-8"));
    assert_eq!(TEXT.repeat(5), text);
}
