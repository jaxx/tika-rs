// SPDX-License-Identifier: Apache-2.0

//! Java: `org.apache.tika.parser.pkg.ArParserTest`.

mod common;

use tika_core::metadata::Metadata;
use tika_core::sax::BodyContentHandler;

// Java: ArParserTest#testEmbedded
#[test]
fn test_embedded() {
    let tracker = common::EmbeddedTrackingParser::default();
    let mut handler = BodyContentHandler::default();
    let mut metadata = Metadata::new();
    for (file, entry) in [
        ("testARofText.ar", "testTXT.txt"),
        ("testARofSND.ar", "testAU.au"),
    ] {
        tracker.reset();
        common::auto_detect_parser()
            .parse(
                &mut common::document_stream(file),
                &mut handler,
                &mut metadata,
                &mut tracker.context(),
            )
            .unwrap();
        let t = tracker.tracked();
        assert_eq!(1, t.filenames.len());
        assert_eq!(1, t.mediatypes.len());
        assert_eq!(1, t.modified_ats.len());
        assert_eq!(Some(entry), t.filenames[0].as_deref());
        let modified_at = t.modified_ats[0].as_deref().unwrap();
        assert!(modified_at.starts_with("201"), "Modified at {modified_at}");
        assert!(t.mediatypes.iter().all(Option::is_none));
        assert!(t.created_ats.iter().all(Option::is_none));
    }
}
