// SPDX-License-Identifier: Apache-2.0

//! Port of `ProbabilisticMimeDetectionTestWithTika`: a selector built
//! with priors of 0.5, inside a `DefaultProbDetector`. Java goes through
//! the `Tika` facade's `detect(InputStream, Metadata)`; here the
//! detector is called the way that does (a `TikaInputStream` and a new
//! `ParseContext`). `testUrlOnly` is unused in Java.

use std::path::Path;
use std::sync::{Arc, LazyLock};

use tika_core::detect::DefaultProbDetector;
use tika_core::detect::Detector;
use tika_core::io::TikaInputStream;
use tika_core::java::io::ByteArrayInputStream;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties};
use tika_core::mime::{
    APPLICATION_XML, APPLICATION_ZIP, MediaType, MediaTypeRegistry, MimeTypes, MimeTypesFactory,
    OCTET_STREAM, ProbabilisticMimeDetectionSelector, ProbabilisticMimeDetectionSelectorBuilder,
    TEXT_PLAIN, TIKA_MIMETYPES_XML,
};
use tika_core::parser::ParseContext;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/mime")
            .join(name),
    )
    .unwrap()
}

/// Java's `MimeTypes.getDefaultMimeTypes()` in tika-core's tests.
static TYPES: LazyLock<Arc<MimeTypes>> = LazyLock::new(|| {
    let custom = fixture("custom-mimetypes.xml");
    Arc::new(MimeTypesFactory::create_from([TIKA_MIMETYPES_XML.as_bytes(), &custom]).unwrap())
});

/// `setUp`: the selector with priors of 0.5, in a `DefaultProbDetector`.
static DETECTOR: LazyLock<DefaultProbDetector> = LazyLock::new(|| {
    let builder = ProbabilisticMimeDetectionSelectorBuilder::new()
        .prior_magic_file_type(0.5)
        .prior_extension_file_type(0.5)
        .prior_meta_file_type(0.5);
    let selector = ProbabilisticMimeDetectionSelector::with_mime_types_and_builder(
        TYPES.clone(),
        Some(&builder),
    );
    DefaultProbDetector::with_selector(selector, Vec::new())
});

fn registry() -> MediaTypeRegistry {
    (*TYPES.get_media_type_registry()).clone()
}

fn detect(bytes: &[u8], metadata: &mut Metadata) -> MediaType {
    let mut tis = TikaInputStream::get(ByteArrayInputStream::new(bytes.to_vec()));
    DETECTOR
        .detect(Some(&mut tis), metadata, &ParseContext::new())
        .unwrap()
}

fn mt(s: &str) -> MediaType {
    MediaType::parse(s).unwrap()
}

/// `testStream`: by content, then again with the name, on one stream.
fn test_stream(expected: &str, url_or_file_name: &str, data: Vec<u8>) {
    let mut tis = TikaInputStream::get(ByteArrayInputStream::new(data));
    let mut metadata = Metadata::new();
    let mime = DETECTOR
        .detect(Some(&mut tis), &mut metadata, &ParseContext::new())
        .unwrap();
    assert_eq!(expected, mime.to_string(), "{url_or_file_name} by content");
    metadata.set(&tika_core_properties::RESOURCE_NAME_KEY, url_or_file_name);
    let mime = DETECTOR
        .detect(Some(&mut tis), &mut metadata, &ParseContext::new())
        .unwrap();
    assert_eq!(expected, mime.to_string(), "{url_or_file_name} with name");
}

fn test_file(expected: &str, file_name: &str) {
    test_stream(expected, file_name, fixture(file_name));
}

fn test_url(expected: &str, url: &str, file: &str) {
    test_stream(expected, url, fixture(file));
}

// Java: ProbabilisticMimeDetectionTestWithTika#testDetection
#[test]
fn test_detection() {
    test_file("image/svg+xml", "circles.svg");
    test_file("image/svg+xml", "circles-with-prefix.svg");
    test_file("image/png", "datamatrix.png");
    test_file("text/html", "test.html");
    test_file("application/xml", "test-iso-8859-1.xml");
    test_file("application/xml", "test-utf8.xml");
    test_file("application/xml", "test-utf8-bom.xml");
    test_file("application/xml", "test-utf16le.xml");
    test_file("application/xml", "test-utf16be.xml");
    test_file("application/xml", "test-long-comment.xml");
    test_file("application/xslt+xml", "stylesheet.xsl");
    test_url(
        "application/rdf+xml",
        "http://www.ai.sri.com/daml/services/owl-s/1.2/Process.owl",
        "test-difficult-rdf1.xml",
    );
    test_url(
        "application/rdf+xml",
        "http://www.w3.org/2002/07/owl#",
        "test-difficult-rdf2.xml",
    );
    // add evil test from TIKA-327
    test_file("text/html", "test-tika-327.html");
    // add another evil html test from TIKA-357
    test_file("text/html", "testlargerbuffer.html");
    // test fragment of HTML with <div> (TIKA-1102)
    test_file("text/html", "htmlfragment");
    // test binary CGM detection (TIKA-1170)
    test_file("image/cgm", "plotutils-bin-cgm-v3.cgm");
    // test HTML detection of malformed file, previously identified as
    // image/cgm (TIKA-1170)
    test_file("text/html", "test-malformed-header.html.bin");
}

fn with_bom(encode: impl Fn(&str) -> Vec<u8>) -> Vec<u8> {
    encode("\u{feff}test")
}

// Java: ProbabilisticMimeDetectionTestWithTika#testByteOrderMark
#[test]
fn test_byte_order_mark() {
    let utf16le = with_bom(|s| s.encode_utf16().flat_map(u16::to_le_bytes).collect());
    let utf16be = with_bom(|s| s.encode_utf16().flat_map(u16::to_be_bytes).collect());
    let utf8 = with_bom(|s| s.as_bytes().to_vec());
    for bytes in [utf16le, utf16be, utf8] {
        assert_eq!(*TEXT_PLAIN, detect(&bytes, &mut Metadata::new()));
    }
}

// Java: ProbabilisticMimeDetectionTestWithTika#testSuperTypes
#[test]
fn test_super_types() {
    let registry = registry();
    assert!(
        registry.is_specialization_of(&mt("text/something; charset=UTF-8"), &mt("text/something"))
    );
    assert!(registry.is_specialization_of(&mt("text/something; charset=UTF-8"), &TEXT_PLAIN));
    assert!(registry.is_specialization_of(&mt("text/something; charset=UTF-8"), &OCTET_STREAM));
    assert!(registry.is_specialization_of(&mt("text/something"), &TEXT_PLAIN));
    assert!(registry.is_specialization_of(&mt("application/something+xml"), &APPLICATION_XML));
    assert!(registry.is_specialization_of(&mt("application/something+zip"), &APPLICATION_ZIP));
    assert!(registry.is_specialization_of(&APPLICATION_XML, &TEXT_PLAIN));
    assert!(registry.is_specialization_of(&mt("application/vnd.apple.iwork"), &APPLICATION_ZIP));
}

// Java: ProbabilisticMimeDetectionTestWithTika#testEmptyDocument
#[test]
fn test_empty_document() {
    assert_eq!(*OCTET_STREAM, detect(&[], &mut Metadata::new()));
    let mut namehint = Metadata::new();
    namehint.set(&tika_core_properties::RESOURCE_NAME_KEY, "test.txt");
    assert_eq!(*TEXT_PLAIN, detect(&[], &mut namehint));
    let mut typehint = Metadata::new();
    typehint.set(&http_headers::CONTENT_TYPE, "text/plain");
    assert_eq!(*TEXT_PLAIN, detect(&[], &mut typehint));
}

// Java: ProbabilisticMimeDetectionTestWithTika#testNotXML
#[test]
fn test_not_xml() {
    assert_eq!(*TEXT_PLAIN, detect(b"<!-- test -->", &mut Metadata::new()));
}

// Java: ProbabilisticMimeDetectionTestWithTika#testMimeMagicStability
#[test]
fn test_mime_magic_stability() {
    for _ in 0..100 {
        test_file("application/vnd.ms-excel", "test.xls");
    }
}

// Java: ProbabilisticMimeDetectionTestWithTika#testMimeMagicClashSamePriority
#[test]
fn test_mime_magic_clash_same_priority() {
    let hello = b"Hello, World!";
    let named = |name: &str| {
        let mut m = Metadata::new();
        m.set(&tika_core_properties::RESOURCE_NAME_KEY, name);
        detect(hello, &mut m)
    };
    // With a filename, picks the right one
    assert_eq!(mt("hello/world-file"), named("test.hello.world"));
    assert_eq!(mt("hello/x-world-hello"), named("test.x-hello-world"));
    // Without, goes for the one that sorts last
    assert_eq!(mt("hello/x-world-hello"), named("testingTESTINGtesting"));
}

#[test]
fn the_selector_runs_after_the_loaded_detectors() {
    let names: Vec<&str> = DETECTOR
        .get_detectors()
        .iter()
        .map(|d| d.class_name())
        .collect();
    assert_eq!(
        vec!["org.apache.tika.mime.ProbabilisticMimeDetectionSelector"],
        names
    );
    let with_one = DefaultProbDetector::with_selector(
        ProbabilisticMimeDetectionSelector::new(),
        vec![Arc::new(tika_core::detect::ZeroSizeFileDetector)],
    );
    let names: Vec<&str> = with_one
        .get_detectors()
        .iter()
        .map(|d| d.class_name())
        .collect();
    assert_eq!(2, names.len());
    assert_eq!(
        "org.apache.tika.mime.ProbabilisticMimeDetectionSelector",
        names[1]
    );
    // DefaultProbDetector() over the default types
    let mut m = Metadata::new();
    let mut tis = TikaInputStream::from_bytes(b"%PDF-1.4\n".to_vec());
    assert_eq!(
        "application/pdf",
        DefaultProbDetector::new()
            .detect(Some(&mut tis), &mut m, &ParseContext::new())
            .unwrap()
            .to_string()
    );
}
