// SPDX-License-Identifier: Apache-2.0

//! Port of `MetadataCharsetDetectorTest`.

use tika_core::detect::{EncodingDetector, MetadataCharsetDetector, ResultType};
use tika_core::io::TikaInputStream;
use tika_core::java::nio::charset::Charset;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties};
use tika_core::parser::ParseContext;

fn detect(metadata: &mut Metadata) -> Option<Charset> {
    let mut tis = TikaInputStream::from_bytes(Vec::new());
    let results = MetadataCharsetDetector
        .detect(Some(&mut tis), metadata, &mut ParseContext::new())
        .unwrap();
    let first = results.first()?;
    assert_eq!(ResultType::Declarative, first.get_result_type());
    Some(first.get_charset())
}

fn cs(name: &str) -> Option<Charset> {
    Some(Charset::for_name(name).unwrap())
}

// Java: MetadataCharsetDetectorTest#testContentTypeHint
#[test]
fn test_content_type_hint() {
    // TIKA-4752: a claimed charset (a zip entry's UTF-8 flag) is used
    let mut m = Metadata::new();
    m.set(
        &tika_core_properties::CONTENT_TYPE_HINT,
        "text/plain; charset=UTF-8",
    );
    assert_eq!(cs("UTF-8"), detect(&mut m));
}

// Java: MetadataCharsetDetectorTest#testContentType
#[test]
fn test_content_type() {
    // ISO-8859-1 normalizes to its windows-1252 superset (WHATWG)
    let mut m = Metadata::new();
    m.set(&http_headers::CONTENT_TYPE, "text/html; charset=ISO-8859-1");
    assert_eq!(cs("windows-1252"), detect(&mut m));
}

// Java: MetadataCharsetDetectorTest#testContentEncoding
#[test]
fn test_content_encoding() {
    let mut m = Metadata::new();
    m.set(&http_headers::CONTENT_ENCODING, "Shift_JIS");
    assert_eq!(cs("Shift_JIS"), detect(&mut m));
}

// Java: MetadataCharsetDetectorTest#testContentTypeWinsOverHint
#[test]
fn test_content_type_wins_over_hint() {
    let mut m = Metadata::new();
    m.set(&http_headers::CONTENT_TYPE, "text/plain; charset=UTF-16");
    m.set(
        &tika_core_properties::CONTENT_TYPE_HINT,
        "text/plain; charset=UTF-8",
    );
    assert_eq!(cs("UTF-16"), detect(&mut m));
}

// Java: MetadataCharsetDetectorTest#testHintWinsOverContentEncoding
#[test]
fn test_hint_wins_over_content_encoding() {
    let mut m = Metadata::new();
    m.set(
        &tika_core_properties::CONTENT_TYPE_HINT,
        "text/plain; charset=UTF-8",
    );
    m.set(&http_headers::CONTENT_ENCODING, "Shift_JIS");
    assert_eq!(cs("UTF-8"), detect(&mut m));
}

// Java: MetadataCharsetDetectorTest#testNoDeclarationIsEmpty
#[test]
fn test_no_declaration_is_empty() {
    assert_eq!(None, detect(&mut Metadata::new()));
    // a content-type with no charset parameter is not a declaration
    let mut m = Metadata::new();
    m.set(&http_headers::CONTENT_TYPE, "text/plain");
    assert_eq!(None, detect(&mut m));
    // an unparseable label is ignored, not thrown
    let mut bad = Metadata::new();
    bad.set(&http_headers::CONTENT_ENCODING, "not-a-charset");
    assert_eq!(None, detect(&mut bad));
}
