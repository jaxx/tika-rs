// SPDX-License-Identifier: Apache-2.0

//! `StandardsExtractingContentHandlerTest` and `StandardsText`, against
//! Tika 4 run in Docker (`tools/golden/dist/tika-app.jar`).
//! `fixtures/standards/testStandardsExtractor.txt` is the text Tika
//! extracts from the Java test's `.txt`; `sampleN.txt` are extra inputs;
//! `java.tsv` holds, for each, every reference Java's
//! `extractStandardReferences(text, 0)` finds:
//! `input<TAB>main<TAB>separator<TAB>second<TAB>identifier<TAB>score<TAB>toString`.

use tika_core::java::java_double_to_string;
use tika_core::metadata::Metadata;
use tika_core::sax::{
    BodyContentHandler, ContentHandler, StandardsExtractingContentHandler, WriteOutContentHandler,
    extract_standard_references, standard_organizations, standard_organizations_regex,
};

const DOC: &str = include_str!("fixtures/standards/testStandardsExtractor.txt");
const JAVA: &str = include_str!("fixtures/standards/java.tsv");
const SAMPLES: [&str; 6] = [
    include_str!("fixtures/standards/sample0.txt"),
    include_str!("fixtures/standards/sample1.txt"),
    include_str!("fixtures/standards/sample2.txt"),
    include_str!("fixtures/standards/sample3.txt"),
    include_str!("fixtures/standards/sample4.txt"),
    include_str!("fixtures/standards/sample5.txt"),
];

// Java: StandardsExtractingContentHandlerTest#testExtractStandards
#[test]
fn test_extract_standards() {
    let mut metadata = Metadata::new();
    let mut handler = StandardsExtractingContentHandler::new(BodyContentHandler::with_limit(-1));
    handler.set_threshold(0.25);
    // the parse's events, as the text parser would send the file
    handler.start_document().unwrap();
    handler.characters(DOC).unwrap();
    handler.end_document().unwrap();
    handler.sync_metadata(&mut metadata);

    let standard_references =
        metadata.get_values(StandardsExtractingContentHandler::STANDARD_REFERENCES);
    assert_eq!("ANSI/TIA 222-G", standard_references[0]);
    assert_eq!("TIA/ANSI 222-G-1", standard_references[1]);
    assert_eq!("FIPS 140-2", standard_references[2]);
    assert_eq!("FIPS 197", standard_references[3]);
}

/// Every reference, its parts and score, as Java finds them.
#[test]
fn references_match_java() {
    let mut actual = String::new();
    let inputs = std::iter::once(("doc".to_string(), DOC)).chain(
        SAMPLES
            .iter()
            .enumerate()
            .map(|(i, s)| (format!("sample{i}"), *s)),
    );
    for (label, text) in inputs {
        for r in extract_standard_references(text, 0.0) {
            actual.push_str(&format!(
                "{label}\t{}\t{}\t{}\t{}\t{}\t{r}\n",
                r.get_main_organization_acronym(),
                r.get_separator().unwrap_or("null"),
                r.get_second_organization_acronym().unwrap_or("null"),
                r.get_identifier(),
                java_double_to_string(r.get_score()),
            ));
        }
    }
    assert_eq!(JAVA, actual);
}

/// The threshold filters by score; the buffer limit cuts the text for the
/// search and for the decorated handler.
#[test]
fn threshold_and_buffer_limit() {
    // Java scores the four 0.25, 0.25, 0.5 and 0.5
    assert_eq!(2, extract_standard_references(DOC, 0.5).len());
    assert!(extract_standard_references(DOC, 0.75).is_empty());

    let mut out = WriteOutContentHandler::with_limit(-1);
    {
        let mut handler = StandardsExtractingContentHandler::new(&mut out);
        handler.set_max_buffer_length(12);
        handler.characters("see ISO 9001").unwrap();
        handler.characters(" and IEEE 802").unwrap();
        handler.end_document().unwrap();
        let mut metadata = Metadata::new();
        handler.sync_metadata(&mut metadata);
        assert_eq!(
            ["ISO 9001"],
            metadata.get_values(StandardsExtractingContentHandler::STANDARD_REFERENCES)
        );
    }
    assert_eq!("see ISO 9001", out.as_string());
}

#[test]
fn organizations() {
    let orgs = standard_organizations();
    assert_eq!(101, orgs.len());
    assert_eq!(
        Some(&"Fédération Aéronautique Internationale"),
        orgs.get("FAI")
    );
    let regex = standard_organizations_regex();
    assert!(regex.starts_with("(3GPP|3GPP2|A4L|AAQG|"), "{regex}");
    assert!(regex.ends_with("|XSF)"), "{regex}");
}
