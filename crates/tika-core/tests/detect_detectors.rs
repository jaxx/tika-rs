// SPDX-License-Identifier: Apache-2.0

//! Ports of `NameDetectorTest` and `ZeroSizeFileDetectorTest`, plus tests
//! for `CompositeDetector`, `DefaultDetector` and `OverrideDetector`
//! (no Java test classes).

mod common;

use std::io;
use std::sync::Arc;

use regex::Regex;
use tika_core::detect::{
    CompositeDetector, DefaultDetector, Detector, NameDetector, OverrideDetector,
    ZeroSizeFileDetector,
};
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, tika_core_properties};
use tika_core::mime::{EMPTY, MediaType, OCTET_STREAM, TEXT_PLAIN};
use tika_core::parser::ParseContext;

fn name_detector() -> NameDetector {
    NameDetector::new(vec![
        (Regex::new(r"(?i).*\.txt").unwrap(), TEXT_PLAIN.clone()),
        (Regex::new("README").unwrap(), TEXT_PLAIN.clone()),
        (
            Regex::new(r".*\.hdr").unwrap(),
            MediaType::application("envi.hdr").unwrap(),
        ),
    ])
}

fn assert_detect(t: &MediaType, name: Option<&str>) {
    let mut metadata = Metadata::new();
    if let Some(name) = name {
        metadata.set(&tika_core_properties::RESOURCE_NAME_KEY, name);
    }
    let got = name_detector()
        .detect(None, &mut metadata, &ParseContext::new())
        .unwrap();
    assert_eq!(*t, got, "{name:?}");
}

// Java: NameDetectorTest#testDetect
#[test]
fn test_detect() {
    let tp = &*TEXT_PLAIN;
    let os = &*OCTET_STREAM;
    assert_detect(tp, Some("text.txt"));
    assert_detect(tp, Some("text.txt ")); // trailing space
    assert_detect(tp, Some("text.txt\n")); // trailing newline
    assert_detect(tp, Some("text.txt?a=b")); // URL query
    assert_detect(tp, Some("text.txt#abc")); // URL fragment
    assert_detect(tp, Some("text%2Etxt")); // URL encoded
    assert_detect(tp, Some("text.TXT")); // case insensitive
    assert_detect(os, Some("text.txt.gz"));

    assert_detect(tp, Some("README"));
    assert_detect(tp, Some(" README ")); // space around
    assert_detect(tp, Some("\tREADME\n")); // other whitespace
    assert_detect(tp, Some("/a/README")); // leading path
    assert_detect(tp, Some("\\b\\README")); // windows path
    assert_detect(os, Some("ReadMe")); // case sensitive
    assert_detect(os, Some("README.NOW"));

    // TIKA-1928 # in the filename
    assert_detect(tp, Some("text.txt"));
    assert_detect(tp, Some("text#.txt")); // # before extension
    assert_detect(tp, Some("text#123.txt")); // # before extension
    assert_detect(tp, Some("text.txt#pdf")); // # after extension

    // TIKA-3783 # before the final .
    assert_detect(tp, Some("ABC#192.168.0.1#2.txt"));

    // Check # as URL fragment too
    assert_detect(tp, Some("http://foo/test.txt?1=2#pdf"));
    assert_detect(tp, Some("http://foo/test.txt#pdf"));

    // tough one
    assert_detect(
        tp,
        Some(" See http://www.example.com:1234/README.txt?a=b#c \n"),
    );
    assert_detect(tp, Some("See README.txt")); // even this!
    assert_detect(os, Some("See README")); // but not this

    assert_detect(
        &MediaType::application("envi.hdr").unwrap(),
        Some("ang20150420t182050_corr_v1e_img.hdr"),
    );

    // test also the zero input cases
    assert_detect(os, Some(""));
    assert_detect(os, None);
}

#[test]
#[should_panic(expected = "URLDecoder: Incomplete trailing escape (%) pattern")]
fn name_detector_malformed_escape_is_javas_illegal_argument() {
    assert_detect(&OCTET_STREAM, Some("text.txt%"));
}

fn detect_bytes(d: &dyn Detector, bytes: &[u8], metadata: &mut Metadata) -> MediaType {
    let mut tis = TikaInputStream::from_bytes(bytes.to_vec());
    d.detect(Some(&mut tis), metadata, &ParseContext::new())
        .unwrap()
}

// Java: ZeroSizeFileDetectorTest#testDetectZeroValue
#[test]
fn test_detect_zero_value() {
    let d = ZeroSizeFileDetector::new();
    assert_eq!(*EMPTY, detect_bytes(&d, b"", &mut Metadata::new()));
}

// Java: ZeroSizeFileDetectorTest#testDetectNonZeroValue
#[test]
fn test_detect_non_zero_value() {
    let d = ZeroSizeFileDetector::new();
    let mut tis = TikaInputStream::from_bytes(b"Testing 1...2...3".to_vec());
    let t = d
        .detect(Some(&mut tis), &mut Metadata::new(), &ParseContext::new())
        .unwrap();
    assert_eq!(*OCTET_STREAM, t);
    // the stream is left where it was
    let mut rest = Vec::new();
    io::Read::read_to_end(&mut tis, &mut rest).unwrap();
    assert_eq!(b"Testing 1...2...3".to_vec(), rest);
}

/// Always answers `t`, and records that it ran.
#[derive(Debug)]
struct Fixed(MediaType);

impl Detector for Fixed {
    fn detect(
        &self,
        _tis: Option<&mut TikaInputStream>,
        _metadata: &mut Metadata,
        _context: &ParseContext,
    ) -> io::Result<MediaType> {
        Ok(self.0.clone())
    }
}

/// A non-Tika detector type (sorts before Tika's own).
#[derive(Debug)]
struct Other;

impl Detector for Other {
    fn detect(
        &self,
        _tis: Option<&mut TikaInputStream>,
        _metadata: &mut Metadata,
        _context: &ParseContext,
    ) -> io::Result<MediaType> {
        Ok(OCTET_STREAM.clone())
    }

    fn class_name(&self) -> &'static str {
        "com.example.OtherDetector"
    }
}

fn mt(s: &str) -> MediaType {
    MediaType::parse(s).unwrap()
}

#[test]
fn composite_keeps_the_most_specific() {
    let registry = MimeTypesRegistry::registry();
    let d = CompositeDetector::with_registry(
        registry,
        vec![
            Arc::new(Fixed(mt("application/zip"))),
            Arc::new(Fixed(mt(
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            ))),
            // unrelated and later: does not replace a specialization
            Arc::new(Fixed(mt("image/png"))),
            Arc::new(Fixed(OCTET_STREAM.clone())),
        ],
        &[],
    );
    assert_eq!(
        mt("application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
        detect_bytes(&d, b"x", &mut Metadata::new())
    );
}

#[test]
fn composite_overrides_and_exclusions() {
    let d = CompositeDetector::new(vec![Arc::new(Fixed(mt("image/png")))]);
    let mut m = Metadata::new();
    m.set(
        &tika_core_properties::CONTENT_TYPE_USER_OVERRIDE,
        "not a type",
    );
    m.set(
        &tika_core_properties::CONTENT_TYPE_PARSER_OVERRIDE,
        "text/x-forced",
    );
    assert_eq!(mt("text/x-forced"), detect_bytes(&d, b"x", &mut m));
    let excluded = CompositeDetector::with_registry(
        Default::default(),
        vec![Arc::new(Fixed(mt("image/png"))), Arc::new(Other)],
        &[std::any::type_name::<Fixed>()],
    );
    assert_eq!(1, excluded.get_detectors().len());
    assert_eq!(
        *OCTET_STREAM,
        detect_bytes(&excluded, b"x", &mut Metadata::new())
    );
}

#[test]
fn default_detector_orders_and_records_magic() {
    let d = DefaultDetector::with_detectors(
        None,
        vec![
            Arc::new(Fixed(OCTET_STREAM.clone())),
            Arc::new(OverrideDetector::new()),
            Arc::new(Other),
        ],
        &[],
    );
    let names: Vec<&str> = d.get_detectors().iter().map(|d| d.class_name()).collect();
    assert_eq!(
        vec![
            std::any::type_name::<OverrideDetector>(),
            "com.example.OtherDetector",
            std::any::type_name::<Fixed>(),
        ],
        names
    );
    let mut m = Metadata::new();
    assert_eq!(
        mt("application/pdf"),
        detect_bytes(&d, b"%PDF-1.4\n", &mut m)
    );
    assert_eq!(
        Some("application/pdf"),
        m.get(&tika_core_properties::CONTENT_TYPE_MAGIC_DETECTED)
    );
}

#[test]
fn default_detector_prefers_container_detection() {
    let zip = b"PK\x03\x04\x14\x00\x00\x00\x08\x00";
    let docx = mt("application/vnd.openxmlformats-officedocument.wordprocessingml.document");
    // more specific than magic
    let d = DefaultDetector::with_detectors(None, vec![Arc::new(Fixed(docx.clone()))], &[]);
    assert_eq!(docx, detect_bytes(&d, zip, &mut Metadata::new()));
    // less specific than magic: magic stays
    let d =
        DefaultDetector::with_detectors(None, vec![Arc::new(Fixed(mt("application/zip")))], &[]);
    let mut m = Metadata::new();
    m.set(&tika_core_properties::RESOURCE_NAME_KEY, "a.docx");
    assert_eq!(docx, detect_bytes(&d, zip, &mut m));
    // unrelated: the container answer wins
    let d = DefaultDetector::with_detectors(None, vec![Arc::new(Fixed(mt("image/png")))], &[]);
    assert_eq!(mt("image/png"), detect_bytes(&d, zip, &mut Metadata::new()));
    // an override short-circuits everything
    let mut m = Metadata::new();
    m.set(
        &tika_core_properties::CONTENT_TYPE_USER_OVERRIDE,
        "text/x-forced",
    );
    assert_eq!(mt("text/x-forced"), detect_bytes(&d, zip, &mut m));
    assert_eq!(
        None,
        m.get(&tika_core_properties::CONTENT_TYPE_MAGIC_DETECTED)
    );
}

#[test]
fn override_detector_reads_parser_then_user_override() {
    let d = OverrideDetector::new();
    let mut m = Metadata::new();
    assert_eq!(
        *OCTET_STREAM,
        d.detect(None, &mut m, &ParseContext::new()).unwrap()
    );
    m.set(
        &tika_core_properties::CONTENT_TYPE_USER_OVERRIDE,
        "text/x-user",
    );
    assert_eq!(
        mt("text/x-user"),
        d.detect(None, &mut m, &ParseContext::new()).unwrap()
    );
    m.set(
        &tika_core_properties::CONTENT_TYPE_PARSER_OVERRIDE,
        "text/x-parser",
    );
    assert_eq!(
        mt("text/x-parser"),
        d.detect(None, &mut m, &ParseContext::new()).unwrap()
    );
}

/// The default types' registry, by value.
struct MimeTypesRegistry;

impl MimeTypesRegistry {
    fn registry() -> tika_core::mime::MediaTypeRegistry {
        tika_core::mime::MimeTypes::get_default_mime_types()
            .get_media_type_registry()
            .clone()
    }
}
