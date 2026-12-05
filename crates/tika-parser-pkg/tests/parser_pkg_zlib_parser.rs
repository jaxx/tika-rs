// SPDX-License-Identifier: Apache-2.0

//! Java: `org.apache.tika.parser.pkg.ZlibParserTest`.

mod common;

use tika_core::metadata::Metadata;
use tika_core::sax::BodyContentHandler;

// Java: ZlibParserTest#testEmbedded
#[test]
fn test_embedded() {
    let tracker = common::EmbeddedTrackingParser::default();
    let mut handler = BodyContentHandler::default();
    let mut metadata = Metadata::new();
    common::auto_detect_parser()
        .parse(
            &mut common::document_stream("testTXT.zlib"),
            &mut handler,
            &mut metadata,
            &mut tracker.context(),
        )
        .unwrap();
    let t = tracker.tracked();
    // Should have found a single text document inside
    assert_eq!(1, t.filenames.len());
    assert_eq!(1, t.mediatypes.len());
    assert_eq!(1, t.modified_ats.len());
    // Won't have names, dates or types, as zlib doesn't have that
    assert_eq!(None, t.filenames[0]);
    assert_eq!(None, t.mediatypes[0]);
    assert_eq!(None, t.created_ats[0]);
    assert_eq!(None, t.modified_ats[0]);
}
