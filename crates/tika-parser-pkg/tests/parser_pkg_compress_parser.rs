// SPDX-License-Identifier: Apache-2.0

//! Java: `org.apache.tika.parser.pkg.CompressParserTest`.

mod common;

use tika_core::metadata::Metadata;
use tika_core::sax::BodyContentHandler;

// Java: CompressParserTest#testEmbedded
#[test]
fn test_embedded() {
    let tracker = common::EmbeddedTrackingParser::default();
    let mut handler = BodyContentHandler::default();
    let mut metadata = Metadata::new();
    common::auto_detect_parser()
        .parse(
            &mut common::document_stream("test-documents.tar.Z"),
            &mut handler,
            &mut metadata,
            &mut tracker.context(),
        )
        .unwrap();
    let t = tracker.tracked();
    // Should find a single entry, for the (compressed) tar file
    assert_eq!(1, t.filenames.len());
    assert_eq!(1, t.mediatypes.len());
    assert_eq!(1, t.modified_ats.len());
    assert_eq!(None, t.filenames[0]);
    assert_eq!(None, t.mediatypes[0]);
    assert_eq!(None, t.modified_ats[0]);
    // Tar file starts with the directory name
    assert_eq!(b"test-documents/", &t.last_seen_start[..15]);
}

// Java: CompressParserTest#testCompressOOM
#[test]
fn test_compress_oom() {
    let e = common::get_xml("testZ_oom.Z")
        .err()
        .expect("should have thrown TikaMemoryLimitException");
    assert_eq!(
        "org.apache.tika.exception.TikaMemoryLimitException",
        e.java_class_name()
    );
}
