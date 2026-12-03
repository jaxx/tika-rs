// SPDX-License-Identifier: Apache-2.0

//! Port of `FileCommandDetectorTest`. Both tests need the `file` command
//! (Java: `assumeTrue`); without it they pass without checking.

use std::sync::Arc;

use tika_core::detect::{
    CompositeDetector, DefaultDetector, Detector, FILE_MIME, FileCommandDetector,
};
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, external_process};
use tika_core::mime::{MediaType, MimeTypes};
use tika_core::parser::ParseContext;

/// `undeclared_entity.xml` (`basic_embedded.xml` has a `<mock>` root,
/// which a custom type claims).
fn test_file() -> TikaInputStream {
    TikaInputStream::from_path(std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/detect/undeclared_entity.xml"
    )))
    .unwrap()
}

fn is_xml(t: &MediaType) -> bool {
    *t == MediaType::new("text", "xml") || *t == MediaType::new("application", "xml")
}

// Java: FileCommandDetectorTest#testBasic
#[test]
fn test_basic() {
    if !FileCommandDetector::check_has_file() {
        eprintln!("skipped: no `file` command");
        return;
    }
    let registry = MimeTypes::get_default_mime_types()
        .get_media_type_registry()
        .clone();
    let detector = CompositeDetector::with_registry(
        registry,
        vec![
            Arc::new(FileCommandDetector::new()),
            Arc::new(DefaultDetector::new()),
        ],
        &[],
    );
    let mut tis = test_file();
    // more than once, to check the stream is reset
    for _ in 0..2 {
        let mut metadata = Metadata::new();
        let answer = detector
            .detect(Some(&mut tis), &mut metadata, &ParseContext::new())
            .unwrap();
        let file_mime = metadata.get(&*FILE_MIME);
        assert!(
            is_xml(&answer),
            "Expected text/xml or application/xml but got: {answer}"
        );
        assert!(
            matches!(file_mime, Some("application/xml" | "text/xml")),
            "Expected application/xml or text/xml but got: {file_mime:?}"
        );
    }
    let mut tis = test_file();
    for _ in 0..2 {
        let answer = detector
            .detect(Some(&mut tis), &mut Metadata::new(), &ParseContext::new())
            .unwrap();
        assert!(
            is_xml(&answer),
            "Expected text/xml or application/xml but got: {answer}"
        );
    }
}

// Java: FileCommandDetectorTest#testIsTimeoutIsExplicitlyFalseOnSuccess
#[test]
fn test_is_timeout_is_explicitly_false_on_success() {
    if !FileCommandDetector::check_has_file() {
        eprintln!("skipped: no `file` command");
        return;
    }
    let mut tis = test_file();
    let mut metadata = Metadata::new();
    FileCommandDetector::new()
        .detect(Some(&mut tis), &mut metadata, &ParseContext::new())
        .unwrap();
    let is_timeout = metadata.get(&*external_process::IS_TIMEOUT);
    assert!(
        is_timeout.is_some(),
        "IS_TIMEOUT must be explicitly recorded even on a successful run"
    );
    assert_eq!(Some("false"), is_timeout);
}

/// Without a working `file` command the detector answers
/// `application/octet-stream` and records nothing.
#[test]
fn missing_command_is_octet_stream() {
    let mut detector = FileCommandDetector::new();
    detector.set_file_path("no-such-file-command-for-tika-rs");
    detector.set_use_mime(true);
    let mut metadata = Metadata::new();
    let answer = detector
        .detect(Some(&mut test_file()), &mut metadata, &ParseContext::new())
        .unwrap();
    assert_eq!(MediaType::new("application", "octet-stream"), answer);
    assert_eq!(0, metadata.len());
}
