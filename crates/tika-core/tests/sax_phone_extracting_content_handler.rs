// SPDX-License-Identifier: Apache-2.0

//! `PhoneExtractingContentHandlerTest` and `CleanPhoneText`, against
//! Tika 4 run in Docker (`tools/golden/dist/tika-app.jar`):
//! `fixtures/phone/testPhoneNumberExtractor.odt.txt` is the text Tika
//! extracts from the Java test's `.odt` (the port has no ODT parser yet),
//! and `fixtures/phone/java.tsv` holds Java's `extractPhoneNumbers` for it
//! (`odt<TAB>[numbers]`) and `clean` + `extractPhoneNumbers` for some
//! obfuscated samples (`sample<TAB>clean<TAB>[numbers]`).

use tika_core::metadata::Metadata;
use tika_core::sax::{
    BodyContentHandler, ContentHandler, PhoneExtractingContentHandler, WriteOutContentHandler,
    clean_phone_text, extract_phone_numbers,
};

const ODT_TEXT: &str = include_str!("fixtures/phone/testPhoneNumberExtractor.odt.txt");
const JAVA: &str = include_str!("fixtures/phone/java.tsv");

/// Java's `List.toString()` of the numbers, split back.
fn java_list(s: &str) -> Vec<String> {
    let inner = s.trim_start_matches('[').trim_end_matches(']');
    if inner.is_empty() {
        Vec::new()
    } else {
        inner.split(", ").map(str::to_string).collect()
    }
}

fn java_rows() -> Vec<Vec<&'static str>> {
    JAVA.lines().map(|l| l.split('\t').collect()).collect()
}

// Java: PhoneExtractingContentHandlerTest#testExtractPhoneNumbers
#[test]
fn test_extract_phone_numbers() {
    let mut metadata = Metadata::new();
    let mut handler = PhoneExtractingContentHandler::new(BodyContentHandler::default());
    // the parse's events, as an ODT parser would send the text
    handler.start_document().unwrap();
    handler.characters(ODT_TEXT).unwrap();
    handler.end_document().unwrap();
    handler.sync_metadata(&mut metadata);

    let phone_numbers = metadata.get_values("phonenumbers");
    let expected = [
        "9498888888",
        "9497777777",
        "9496666666",
        "9495555555",
        "4193404645",
        "9044687081",
        "2604094811",
    ];
    assert_eq!(expected.len(), phone_numbers.len());
    for (want, got) in expected.iter().zip(phone_numbers) {
        assert!(got.contains(want), "{got} should contain {want}");
    }
    // the numbers are added once
    handler.sync_metadata(&mut metadata);
    assert_eq!(expected.len(), metadata.get_values("phonenumbers").len());
}

/// The handler collects text across calls: a number split between
/// `characters` events is still found, and the text is passed on.
#[test]
fn numbers_split_across_events() {
    let mut body = WriteOutContentHandler::default();
    {
        let mut handler = PhoneExtractingContentHandler::new(&mut body);
        handler.characters("call 949-").unwrap();
        handler.characters("888-8888").unwrap();
        handler.end_document().unwrap();
        let mut metadata = Metadata::new();
        handler.sync_metadata(&mut metadata);
        assert_eq!(["9498888888"], metadata.get_values("phonenumbers"));
    }
    assert_eq!("call 949-888-8888", body.as_string());
}

#[test]
fn odt_text_matches_java() {
    let rows = java_rows();
    assert_eq!("odt", rows[0][0]);
    assert_eq!(java_list(rows[0][1]), extract_phone_numbers(ODT_TEXT));
}

#[test]
fn clean_and_extract_match_java() {
    let rows = java_rows();
    assert!(rows.len() > 1);
    for row in &rows[1..] {
        let (sample, clean, numbers) = (row[0], row[1], row[2]);
        assert_eq!(clean, clean_phone_text(sample), "clean({sample:?})");
        assert_eq!(
            java_list(numbers),
            extract_phone_numbers(sample),
            "extractPhoneNumbers({sample:?})"
        );
    }
}
