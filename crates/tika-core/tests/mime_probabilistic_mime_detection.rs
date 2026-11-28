// SPDX-License-Identifier: Apache-2.0

//! Port of `ProbabilisticMimeDetectionTest`. `testUrlOnly` is unused in
//! Java. The selector runs over the default types plus the test class
//! path's `custom-mimetypes.xml`, which Java's default loader picks up.

use std::path::Path;
use std::sync::{Arc, LazyLock};

use tika_core::detect::Detector;
use tika_core::io::TikaInputStream;
use tika_core::java::io::ByteArrayInputStream;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties};
use tika_core::mime::{
    APPLICATION_XML, APPLICATION_ZIP, MediaType, MediaTypeRegistry, MimeTypes, MimeTypesFactory,
    OCTET_STREAM, ProbabilisticMimeDetectionSelector, TEXT_PLAIN, TIKA_MIMETYPES_XML,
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

/// `setUp`: `new ProbabilisticMimeDetectionSelector()`.
fn selector() -> ProbabilisticMimeDetectionSelector {
    ProbabilisticMimeDetectionSelector::with_mime_types(TYPES.clone())
}

static DETECTOR: LazyLock<ProbabilisticMimeDetectionSelector> = LazyLock::new(selector);

fn registry() -> MediaTypeRegistry {
    (*DETECTOR.get_media_type_registry()).clone()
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

// Java: ProbabilisticMimeDetectionTest#testDetection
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

// Java: ProbabilisticMimeDetectionTest#testByteOrderMark
#[test]
fn test_byte_order_mark() {
    let utf16le = with_bom(|s| s.encode_utf16().flat_map(u16::to_le_bytes).collect());
    let utf16be = with_bom(|s| s.encode_utf16().flat_map(u16::to_be_bytes).collect());
    let utf8 = with_bom(|s| s.as_bytes().to_vec());
    for bytes in [utf16le, utf16be, utf8] {
        assert_eq!(*TEXT_PLAIN, detect(&bytes, &mut Metadata::new()));
    }
}

// Java: ProbabilisticMimeDetectionTest#testSuperTypes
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

// Java: ProbabilisticMimeDetectionTest#testEmptyDocument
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

// Java: ProbabilisticMimeDetectionTest#testNotXML
#[test]
fn test_not_xml() {
    assert_eq!(*TEXT_PLAIN, detect(b"<!-- test -->", &mut Metadata::new()));
}

// Java: ProbabilisticMimeDetectionTest#testMimeMagicStability
#[test]
fn test_mime_magic_stability() {
    for _ in 0..100 {
        test_file("application/vnd.ms-excel", "test.xls");
    }
}

// Java: ProbabilisticMimeDetectionTest#testMimeMagicClashSamePriority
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

// Java: ProbabilisticMimeDetectionTest#testTIKA2237
#[test]
fn test_tika2237() {
    let mut metadata = Metadata::new();
    metadata.add(
        &http_headers::CONTENT_TYPE,
        &MediaType::text("javascript").unwrap().to_string(),
    );
    let script = "function() {};\ntry {\n    window.location = 'index.html';\n} catch (e) {\n    console.log(e);\n}";
    let mut tis = TikaInputStream::from_bytes(script.as_bytes().to_vec());
    let detected = selector()
        .detect(Some(&mut tis), &mut metadata, &ParseContext::new())
        .unwrap();
    assert_eq!(MediaType::text("javascript").unwrap(), detected);
}

/// expected, bytes, resource name, `Content-Type`
type Case<'a> = (&'a str, Option<&'a [u8]>, Option<&'a str>, Option<&'a str>);

/// One detection over the default types (no custom ones); `None` bytes is
/// Java's `null` stream.
fn jdk_case(
    s: &ProbabilisticMimeDetectionSelector,
    bytes: Option<&[u8]>,
    name: Option<&str>,
    content_type: Option<&str>,
) -> String {
    let mut m = Metadata::new();
    if let Some(name) = name {
        m.set(&tika_core_properties::RESOURCE_NAME_KEY, name);
    }
    if let Some(t) = content_type {
        m.set(&http_headers::CONTENT_TYPE, t);
    }
    let mut tis = bytes.map(|b| TikaInputStream::from_bytes(b.to_vec()));
    s.detect(tis.as_mut(), &mut m, &ParseContext::new())
        .unwrap()
        .to_string()
}

/// Hints that agree and disagree, a custom builder (with Java's
/// `magic_trust` quirk) and thresholds; expectations from JDK 21 with
/// the Tika jar.
#[test]
fn weighing_matches_java() {
    use tika_core::mime::ProbabilisticMimeDetectionSelectorBuilder as Builder;
    let png = fixture("datamatrix.png");
    let pdf = b"%PDF-1.4\nhello".as_slice();
    let html = b"<html><body>hi</body></html>".as_slice();
    let text = b"Hello there, plain words".as_slice();
    let d = ProbabilisticMimeDetectionSelector::new();
    let cases: &[Case] = &[
        ("text/plain", Some(text), Some("x.pdf"), None),
        (
            "application/octet-stream",
            Some(pdf),
            Some("x.txt"),
            Some("text/html"),
        ),
        ("image/png", Some(&png), Some("a.jpg"), None),
        ("image/jpeg", Some(&png), Some("a.jpg"), Some("image/jpeg")),
        (
            "application/octet-stream",
            Some(html),
            Some("a.xml"),
            Some("application/pdf"),
        ),
        ("text/html", Some(html), None, Some("application/xhtml+xml")),
        // no stream: no magic candidates, so the root type
        ("application/octet-stream", None, Some("x.pdf"), None),
        (
            "application/octet-stream",
            None,
            Some("x.pdf"),
            Some("text/html"),
        ),
        ("text/plain", Some(text), Some("http://h/a/b.pdf?q=1"), None),
        ("text/plain", Some(text), None, Some("not a type")),
    ];
    for (expected, bytes, name, t) in cases {
        assert_eq!(*expected, jdk_case(&d, *bytes, *name, *t), "{name:?} {t:?}");
    }

    // magic_trust set: the selector takes extension_neg's 0.05
    let quirk = ProbabilisticMimeDetectionSelector::with_builder(
        &Builder::new().magic_trust(0.3).extension_neg(0.05),
    );
    assert_eq!(
        "application/pdf",
        jdk_case(&quirk, Some(text), Some("x.pdf"), None)
    );
    assert_eq!(
        "text/plain",
        jdk_case(&quirk, Some(pdf), Some("x.txt"), None)
    );

    // Java returns null here (the best estimate is the absent metadata
    // type); the selector gives the root type
    let null = Builder::new()
        .prior_magic_file_type(0.01)
        .threshold(0.05)
        .build2();
    assert_eq!(
        "application/octet-stream",
        jdk_case(&null, Some(pdf), None, None)
    );

    let high = Builder::new().threshold(0.95).build2();
    assert_eq!(
        "application/octet-stream",
        jdk_case(&high, Some(&png), None, None)
    );
    assert_eq!(
        "image/png",
        jdk_case(&high, Some(&png), Some("a.png"), Some("image/png"))
    );
}
