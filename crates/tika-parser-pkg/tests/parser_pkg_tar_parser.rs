// SPDX-License-Identifier: Apache-2.0

//! Java: `org.apache.tika.parser.pkg.TarParserTest`. The comic book
//! tests (`testComicBookCover`, `testZipNamedCbt`,
//! `testComicBookCoverEntryEncoding`) wait on `ComicBookTarParser`.

mod common;

use tika_core::metadata::Metadata;
use tika_core::sax::BodyContentHandler;

// Java: TarParserTest#testEmbedded
#[test]
fn test_embedded() {
    let tracker = common::EmbeddedTrackingParser::default();
    let mut handler = BodyContentHandler::default();
    let mut metadata = Metadata::new();
    common::auto_detect_parser()
        .parse(
            &mut common::document_stream("test-documents.tar"),
            &mut handler,
            &mut metadata,
            &mut tracker.context(),
        )
        .unwrap();
    let t = tracker.tracked();
    // Should have found all 9 documents, but not the directory
    assert_eq!(9, t.filenames.len());
    assert_eq!(9, t.mediatypes.len());
    assert_eq!(9, t.modified_ats.len());
    // Should have names but not content types, as tar doesn't
    //  store the content types
    let names: Vec<&str> = t.filenames.iter().map(|n| n.as_deref().unwrap()).collect();
    assert_eq!(
        vec![
            "test-documents/testEXCEL.xls",
            "test-documents/testHTML.html",
            "test-documents/testOpenOffice2.odt",
            "test-documents/testPDF.pdf",
            "test-documents/testPPT.ppt",
            "test-documents/testRTF.rtf",
            "test-documents/testTXT.txt",
            "test-documents/testWORD.doc",
            "test-documents/testXML.xml",
        ],
        names
    );
    assert!(t.mediatypes.iter().all(Option::is_none));
    assert!(t.created_ats.iter().all(Option::is_none));
    for m in &t.modified_ats {
        let m = m.as_deref().unwrap();
        assert!(m.starts_with("20"), "Modified at {m}");
    }
}
