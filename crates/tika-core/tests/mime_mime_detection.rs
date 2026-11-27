// SPDX-License-Identifier: Apache-2.0

//! Port of `MimeDetectionTest`. `testUrlOnly` is unused in Java.

mod common;

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use common::JavaRandom;
use tika_core::detect::{DefaultDetector, Detector};
use tika_core::io::TikaInputStream;
use tika_core::java::io::ByteArrayInputStream;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties};
use tika_core::mime::{
    APPLICATION_XML, APPLICATION_ZIP, MediaType, MimeTypes, MimeTypesFactory, OCTET_STREAM,
    TEXT_HTML, TEXT_PLAIN, TIKA_MIMETYPES_XML,
};
use tika_core::parser::ParseContext;

fn mime_types() -> &'static MimeTypes {
    MimeTypes::get_default_mime_types()
}

/// The default types plus the test class path's `custom-mimetypes.xml`
/// (Java's default loader picks it up in tika-core's tests).
static WITH_CUSTOM: LazyLock<MimeTypes> = LazyLock::new(|| {
    let custom = std::fs::read(fixture_path("custom-mimetypes.xml")).unwrap();
    MimeTypesFactory::create_from([TIKA_MIMETYPES_XML.as_bytes(), &custom]).unwrap()
});

fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mime")
        .join(name)
}

fn mt(s: &str) -> MediaType {
    MediaType::parse(s).unwrap()
}

fn detect_in(types: &MimeTypes, bytes: &[u8], metadata: &mut Metadata) -> MediaType {
    let mut tis = TikaInputStream::from_bytes(bytes.to_vec());
    types
        .detect(Some(&mut tis), metadata, &ParseContext::new())
        .unwrap()
}

fn assert_detected(expected: &MediaType, bytes: &[u8]) {
    assert_eq!(
        *expected,
        detect_in(mime_types(), bytes, &mut Metadata::new())
    );
}

fn detect(bytes: &[u8], name: Option<&str>) -> MediaType {
    let mut metadata = Metadata::new();
    if let Some(name) = name {
        metadata.set(&tika_core_properties::RESOURCE_NAME_KEY, name);
    }
    detect_in(mime_types(), bytes, &mut metadata)
}

fn detect_with_type(bytes: &[u8], content_type: &str) -> MediaType {
    let mut metadata = Metadata::new();
    metadata.set(&http_headers::CONTENT_TYPE, content_type);
    detect_in(mime_types(), bytes, &mut metadata)
}

/// `testStream`: by content, then again with the name, on one stream.
fn test_stream(expected: &str, url_or_file_name: &str, data: Vec<u8>) {
    let mut tis = TikaInputStream::get(ByteArrayInputStream::new(data));
    let mut metadata = Metadata::new();
    let mime = mime_types()
        .detect(Some(&mut tis), &mut metadata, &ParseContext::new())
        .unwrap();
    assert_eq!(expected, mime.to_string(), "{url_or_file_name} by content");
    metadata.set(&tika_core_properties::RESOURCE_NAME_KEY, url_or_file_name);
    let mime = mime_types()
        .detect(Some(&mut tis), &mut metadata, &ParseContext::new())
        .unwrap();
    assert_eq!(expected, mime.to_string(), "{url_or_file_name} with name");
}

fn test_file(expected: &str, file_name: &str) {
    let data = std::fs::read(fixture_path(file_name)).unwrap();
    test_stream(expected, file_name, data);
}

fn test_url(expected: &str, url: &str, file: &str) {
    let data = std::fs::read(fixture_path(file)).unwrap();
    test_stream(expected, url, data);
}

fn test_url_without_content(expected: &str, url: &str) {
    let mut metadata = Metadata::new();
    metadata.set(&tika_core_properties::RESOURCE_NAME_KEY, url);
    let mime = mime_types()
        .detect(None, &mut metadata, &ParseContext::new())
        .unwrap();
    assert_eq!(expected, mime.to_string(), "{url} by name only");
}

fn header(offset: usize, ascii: &str) -> Vec<u8> {
    let mut h = vec![0u8; 128];
    h[offset..offset + ascii.len()].copy_from_slice(ascii.as_bytes());
    h
}

fn bytes(values: &[u32]) -> Vec<u8> {
    let mut b = vec![0u8; 64];
    for (i, &v) in values.iter().enumerate() {
        b[i] = v as u8;
    }
    b
}

fn hex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn utf16(s: &str, big_endian: bool) -> Vec<u8> {
    s.encode_utf16()
        .flat_map(|u| {
            if big_endian {
                u.to_be_bytes()
            } else {
                u.to_le_bytes()
            }
        })
        .collect()
}

fn utf32(s: &str, big_endian: bool) -> Vec<u8> {
    s.chars()
        .flat_map(|c| {
            let u = c as u32;
            if big_endian {
                u.to_be_bytes()
            } else {
                u.to_le_bytes()
            }
        })
        .collect()
}

fn tga_header(id_length: u8, map_type: u8, image_type: u8, entry_size: u8, depth: u8) -> Vec<u8> {
    let mut h = vec![0u8; 64];
    h[0] = id_length;
    h[1] = map_type;
    h[2] = image_type;
    if map_type == 1 {
        // 256 entries
        h[6] = 1;
        h[7] = entry_size;
    }
    h[12] = 32;
    h[14] = 32;
    h[16] = depth;
    h
}

fn packets(first: usize, size: usize, count: usize) -> Vec<u8> {
    let mut b = vec![0u8; 1024];
    for i in 0..count {
        b[first + i * size] = 0x47;
    }
    b
}

// Java: MimeDetectionTest#testDetection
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
    // TIKA-327
    test_file("text/html", "test-tika-327.html");
    // TIKA-357
    test_file("text/html", "testlargerbuffer.html");
    // fragment of HTML with <div> (TIKA-1102)
    test_file("text/html", "htmlfragment");
    // fragment with <iframe> and a misleading suffix
    test_file("text/html", "test-html-snippet-iframe.jsp");
    // binary CGM (TIKA-1170)
    test_file("image/cgm", "plotutils-bin-cgm-v3.cgm");
    // malformed HTML once taken for image/cgm (TIKA-1170)
    test_file("text/html", "test-malformed-header.html.bin");
    // GCMD Directory Interchange Format (TIKA-1561)
    test_file("application/dif+xml", "brwNIMS_2014.dif");
    // truncated xml is still xml (TIKA-3596)
    test_file("application/xml", "truncated-utf16-xml.xyz");
    // Android binary XML beats the *.xml glob (TIKA-4747)
    test_file("application/vnd.android.axml", "test-android-binary.xml");
}

// Java: MimeDetectionTest#testHtmlMagicNeedsTagEnd
#[test]
fn test_html_magic_needs_tag_end() {
    let pad = " ".repeat(200);
    let not_html = [
        "<htmlPath><![CDATA[TmplData\\tmpl.html]]></htmlPath>".to_string(),
        format!("<flashTemplate><info>{pad}<htmlPath>x</htmlPath></info></flashTemplate>"),
        format!("<root>{pad}<htmlContent>x</htmlContent></root>"),
    ];
    for xml in &not_html {
        assert_detected(&TEXT_PLAIN, xml.as_bytes());
        assert_eq!(
            *APPLICATION_XML,
            detect(xml.as_bytes(), Some("flashTemplate.xml")),
            "{xml}"
        );
    }
    let html = [
        "<html><body>x</body></html>".to_string(),
        "<HTML>\n<body>x</body></HTML>".to_string(),
        "<html\nlang=\"en\"><body>x</body></html>".to_string(),
        format!("{}<html><body>x</body></html>", "garbage\n".repeat(30)),
    ];
    for h in &html {
        assert_detected(&TEXT_HTML, h.as_bytes());
    }
}

// Java: MimeDetectionTest#testOs2BitmapArrayIsNotAnIcon
#[test]
fn test_os2_bitmap_array_is_not_an_icon() {
    for tag in ["BM", "IC", "CI", "CP", "PT"] {
        let mut b = vec![0u8; 64];
        b[0] = b'B';
        b[1] = b'A';
        b[2] = 0x28;
        b[6] = 0x2e;
        b[14] = tag.as_bytes()[0];
        b[15] = tag.as_bytes()[1];
        assert_eq!(
            mt("image/x-os2-graphics; charset=binary"),
            detect(&b, None),
            "{tag}"
        );
    }
}

// Java: MimeDetectionTest#testTgaDetection
#[test]
fn test_tga_detection() {
    let tga = mt("image/x-tga");
    let cursor = mt("image/x-win-bitmap");
    assert_detected(&tga, &tga_header(0, 0, 2, 0, 24));
    assert_detected(&tga, &tga_header(5, 0, 2, 0, 32));
    assert_detected(&tga, &tga_header(0, 0, 10, 0, 32));
    assert_detected(&tga, &tga_header(0, 0, 2, 0, 15));
    assert_detected(&tga, &tga_header(3, 0, 2, 0, 15));
    assert_detected(&tga, &tga_header(0, 0, 3, 0, 8));
    assert_detected(&tga, &tga_header(0, 0, 11, 0, 8));
    assert_detected(&tga, &tga_header(0, 1, 1, 24, 8));
    assert_detected(&tga, &tga_header(0, 1, 9, 24, 8));
    let mut stray_entry_size = tga_header(0, 0, 2, 0, 24);
    stray_entry_size[7] = 24;
    assert_detected(&tga, &stray_entry_size);

    assert_detected(&OCTET_STREAM, &tga_header(0, 0, 2, 0, 7));
    assert_detected(&OCTET_STREAM, &tga_header(1, 0, 2, 0, 7));
    assert_detected(&OCTET_STREAM, &tga_header(0, 1, 1, 7, 8));
    assert_detected(&OCTET_STREAM, &tga_header(0, 1, 1, 24, 99));
    let mut one_image = tga_header(0, 0, 2, 0, 24);
    one_image[4] = 1;
    assert_detected(&cursor, &one_image);
    let mut no_images = tga_header(0, 0, 2, 0, 24);
    no_images[16] = 0;
    assert_detected(&OCTET_STREAM, &no_images);
    let mut images256 = tga_header(0, 0, 2, 0, 24);
    images256[5] = 1;
    assert_detected(&OCTET_STREAM, &images256);
    let mut lotus = vec![0u8; 64];
    lotus[2] = 2;
    lotus[4] = 4;
    lotus[5] = 4;
    assert_detected(&mt("application/vnd.lotus-1-2-3;version=1"), &lotus);
}

// Java: MimeDetectionTest#testAnimatedCursorDetection
#[test]
fn test_animated_cursor_detection() {
    let ani = mt("application/x-navi-animation");
    let mut acon = vec![0u8; 64];
    acon[..4].copy_from_slice(b"RIFF");
    acon[4] = 56;
    acon[8..16].copy_from_slice(b"ACONanih");
    assert_detected(&ani, &acon);
    assert_eq!(ani, detect(&acon, Some("pointer.cur")));
}

// Java: MimeDetectionTest#testWoffDetection
#[test]
fn test_woff_detection() {
    assert_detected(&mt("font/woff"), &header(0, "wOFF\0\u{1}\0\0"));
    assert_detected(&mt("font/woff"), &header(0, "wOFFOTTO"));
    assert_detected(&mt("font/woff2"), &header(0, "wOF2\0\u{1}\0\0"));
    assert_detected(&OCTET_STREAM, &header(0, "wOFFxxxx"));
}

// Java: MimeDetectionTest#testSquashfsDetection
#[test]
fn test_squashfs_detection() {
    let squashfs = mt("application/vnd.squashfs");
    let mut le = header(0, "hsqs");
    le[28] = 4;
    assert_detected(&squashfs, &le);
    let mut be = header(0, "sqsh");
    be[29] = 3;
    assert_detected(&squashfs, &be);
    assert_detected(&OCTET_STREAM, &header(0, "hsqs"));
}

// Java: MimeDetectionTest#testAdobeSwatchExchangeDetection
#[test]
fn test_adobe_swatch_exchange_detection() {
    assert_detected(
        &mt("application/x-adobe-swatch-exchange"),
        &header(0, "ASEF\0\u{1}\0\0"),
    );
    assert_detected(&OCTET_STREAM, &header(0, "ASEF\0\u{2}\0\0"));
}

// Java: MimeDetectionTest#testPalmDocDetection
#[test]
fn test_palm_doc_detection() {
    assert_detected(&mt("application/x-aportisdoc"), &header(60, "TEXtREAd"));
    assert_detected(
        &mt("application/x-mobipocket-ebook"),
        &header(60, "BOOKMOBI"),
    );
}

// Java: MimeDetectionTest#testBinaryPgpSignatureDetection
#[test]
fn test_binary_pgp_signature_detection() {
    let sig = mt("application/pgp-signature");
    assert_detected(
        &sig,
        &bytes(&[0x89, 0x01, 0x1c, 0x04, 0x00, 0x01, 0x08, 0x00]),
    );
    assert_detected(&sig, &bytes(&[0x88, 0x75, 0x04, 0x01, 0x16, 0x08, 0x00]));
    assert_detected(&sig, &bytes(&[0x88, 0x3f, 0x03, 0x05, 0x00, 0x3f, 0xc0]));
    assert_detected(
        &OCTET_STREAM,
        &bytes(&[0x89, 0x01, 0x1c, 0x04, 0x00, 0x07, 0x08]),
    );
    assert_detected(
        &sig,
        &bytes(&[0xc2, 0x75, 0x06, 0x00, 0x1b, 0x0a, 0x00, 0x00, 0x00, 0x29]),
    );
    assert_detected(
        &sig,
        &bytes(&[0xc2, 0xc0, 0x1c, 0x04, 0x00, 0x01, 0x08, 0x00]),
    );
    assert_detected(
        &OCTET_STREAM,
        &bytes(&[0xc2, 0x75, 0x06, 0x1f, 0x1b, 0x0a, 0x00]),
    );
    assert_detected(
        &mt("image/png"),
        &bytes(&[
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52,
        ]),
    );
}

// Java: MimeDetectionTest#testEmbeddedOpenTypeVersions
#[test]
fn test_embedded_open_type_versions() {
    let eot = mt("application/vnd.ms-fontobject");
    for version in [[0u8, 0, 1, 0], [1, 0, 2, 0], [2, 0, 2, 0]] {
        let mut b = header(34, "LP");
        b[8..12].copy_from_slice(&version);
        assert_detected(&eot, &b);
    }
}

// Java: MimeDetectionTest#testBitTorrentFirstKeys
#[test]
fn test_bit_torrent_first_keys() {
    let torrent = mt("application/x-bittorrent");
    assert_detected(&torrent, b"d8:announce35:udp://tracker");
    assert_detected(&torrent, b"d13:announce-listll35:udp");
    assert_detected(&torrent, b"d7:comment5:hello4:infod");
    assert_detected(&torrent, b"d4:infod6:lengthi1024e");
}

// Java: MimeDetectionTest#testMxfDetection
#[test]
fn test_mxf_detection() {
    assert_detected(
        &mt("application/mxf"),
        &bytes(&[
            0x06, 0x0e, 0x2b, 0x34, 0x02, 0x05, 0x01, 0x01, 0x0d, 0x01, 0x02, 0x01, 0x01, 0x02,
            0x04, 0x00,
        ]),
    );
}

// Java: MimeDetectionTest#testJavaSerializationDetection
#[test]
fn test_java_serialization_detection() {
    let ser = mt("application/java-serialized-object");
    assert_detected(
        &ser,
        &bytes(&[0xac, 0xed, 0x00, 0x05, 0x73, 0x72, 0x00, 0x10]),
    );
    assert_detected(&ser, &bytes(&[0xac, 0xed, 0x00, 0x05, 0x77, 0x04]));
    assert_detected(&OCTET_STREAM, &bytes(&[0xac, 0xed, 0x53, 0xab, 0x49]));
}

// Java: MimeDetectionTest#testHtmlFragmentDetection
#[test]
fn test_html_fragment_detection() {
    for s in [
        "<meta http-equiv=\"Content-Type\" content=\"text/html\">",
        "<br />\n<b>Warning</b>:  filesize()",
        "<p><a href='http://example.com'>x</a>",
        "</b> <br>\n<font face=Arial>",
        "<script type='text/javascript'>\nvar x = 1;",
        "<SMALL>x</SMALL>",
    ] {
        assert_detected(&TEXT_HTML, s.as_bytes());
    }
    assert_detected(&TEXT_PLAIN, b"<abbr title=x>");
    assert_detected(&TEXT_PLAIN, b"<bread> and butter");
    // injected analytics in front of a real document
    assert_detected(
        &mt("application/pdf"),
        b"<script>\n  (function(i,s,o,g,r,a,m){})\n</script>\n%PDF-1.4\n",
    );
    let xhtml = format!(
        "<script src=\"urchin.js\"></script>\n{}<html xmlns=\"http://www.w3.org/1999/xhtml\">",
        "<!-- x -->\n".repeat(12)
    );
    assert_detected(&mt("application/xhtml+xml"), xhtml.as_bytes());
    // a .xml name still picks XML, except for roots text/html claims (TIKA-377)
    let table = b"<table name=\"t\"><row id=\"1\"/></table>";
    assert_eq!(*APPLICATION_XML, detect(table, Some("test.xml")));
    assert_eq!(*TEXT_HTML, detect(table, Some("test.html")));
    assert_eq!(*TEXT_HTML, detect(table, None));
    assert_eq!(*TEXT_HTML, detect(b"<p>x</p>", Some("test.xml")));
    assert_eq!(
        *TEXT_HTML,
        detect(b"<br />\n<b>Warning</b>: x", Some("test.php"))
    );
}

// Java: MimeDetectionTest#testAsxWithoutXmlDeclaration
#[test]
fn test_asx_without_xml_declaration() {
    let asx = mt("application/x-ms-asx");
    assert_detected(&asx, b"<ASX version = \"3.0\">\n<Entry>");
    assert_detected(&asx, b"<Asx Version=\"3.0\"><Entry>");
}

// Java: MimeDetectionTest#testMpegTransportStream
#[test]
fn test_mpeg_transport_stream() {
    let ts = mt("video/mp2t");
    assert_detected(&ts, &packets(0, 188, 5));
    assert_detected(&ts, &packets(4, 192, 5));
    assert_detected(&OCTET_STREAM, &packets(0, 188, 4));
}

// Java: MimeDetectionTest#testMarcWithBlankBibliographicLevel
#[test]
fn test_marc_with_blank_bibliographic_level() {
    assert_detected(
        &mt("application/marc"),
        b"01252na  a2200325   4500001001300000",
    );
}

// Java: MimeDetectionTest#testDerCrlAndCertificateAnySignatureAlgorithm
#[test]
fn test_der_crl_and_certificate_any_signature_algorithm() {
    let crl = mt("application/pkix-crl");
    assert_detected(
        &crl,
        &bytes(&[
            0x30, 0x82, 0x01, 0x17, 0x30, 0x81, 0xbe, 0x02, 0x01, 0x01, 0x30, 0x0a, 0x06, 0x08,
            0x2a, 0x81, 0x1c, 0xcf, 0x55, 0x01, 0x83, 0x75,
        ]),
    );
    assert_detected(
        &crl,
        &bytes(&[
            0x30, 0x81, 0xa0, 0x30, 0x48, 0x02, 0x01, 0x01, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65,
            0x70,
        ]),
    );
    let mut crl_v1 = vec![0u8; 64];
    let crl_head: [u8; 33] = [
        0x30, 0x81, 0x91, 0x30, 0x38, 0x30, 0x0a, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04,
        0x03, 0x02, 0x30, 0x0c, 0x31, 0x0a, 0x30, 0x08, 0x06, 0x03, 0x55, 0x04, 0x03, 0x0c, 0x01,
        0x54, 0x17, 0x0d,
    ];
    crl_v1[..33].copy_from_slice(&crl_head);
    crl_v1[33..46].copy_from_slice(b"261105180134Z");
    assert_detected(&crl, &crl_v1);
    let cert = mt("application/x-x509-cert;format=der");
    assert_detected(
        &cert,
        &bytes(&[
            0x30, 0x82, 0x0a, 0x5d, 0x30, 0x82, 0x0a, 0x0c, 0xa0, 0x03, 0x02, 0x01, 0x02, 0x02,
            0x11, 0x00,
        ]),
    );
    let mut v1 = vec![0u8; 128];
    let head: [u8; 42] = [
        0x30, 0x82, 0x02, 0x7c, 0x30, 0x81, 0xe5, 0x02, 0x01, 0x01, 0x30, 0x0d, 0x06, 0x09, 0x2a,
        0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b, 0x05, 0x00, 0x30, 0x0b, 0x31, 0x09, 0x30,
        0x07, 0x06, 0x03, 0x55, 0x04, 0x03, 0x0c, 0x00, 0x30, 0x1e, 0x17, 0x0d,
    ];
    v1[..42].copy_from_slice(&head);
    v1[42..70].copy_from_slice(b"250101000000Z\x17\r260101000000Z");
    assert_detected(&cert, &v1);
    let mut tsr = bytes(&[
        0x30, 0x82, 0x0a, 0xb5, 0x30, 0x15, 0x02, 0x01, 0x00, 0x30, 0x10, 0x0c, 0x0e,
    ]);
    tsr[13..27].copy_from_slice(b"Operation Okay");
    let token: [u8; 15] = [
        0x30, 0x82, 0x0a, 0x9a, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02,
    ];
    tsr[27..42].copy_from_slice(&token);
    assert_detected(&mt("application/timestamp-reply"), &tsr);
    assert_detected(
        &OCTET_STREAM,
        &bytes(&[
            0x30, 0x82, 0x01, 0x0a, 0x30, 0x81, 0xb1, 0x02, 0x01, 0x00, 0x30, 0x46, 0x31, 0x0b,
        ]),
    );
}

// Java: MimeDetectionTest#testSubRipLineEndings
#[test]
fn test_sub_rip_line_endings() {
    let srt = mt("application/x-subrip");
    for eol in ["\n", "\r", "\r\n"] {
        let s = format!("1{eol}00:00:01,000 --> 00:00:02,000{eol}Hi");
        assert_detected(&srt, s.as_bytes());
    }
}

// Java: MimeDetectionTest#testBinaryContentRefusesTextGlob
#[test]
fn test_binary_content_refuses_text_glob() {
    let cases = [
        (
            "AccountManager.js",
            "0000001c000000b9000000c5fcc6bf73b9000000000000000000000000000000\
             0081030000f0000000b900000031000000c1030000000000003b000000000000\
             0000000000000000000000000022000000000000000010000000010000016368",
        ),
        (
            "overlay.xul",
            "42c073b9000000002306000096000000b9000000720000002b02000000000000\
             360000000000000000000000000000005d000000000000000430000001010000\
             016368726f6d653a2f2f676c6f62616c2f636f6e74656e742f42726f77736572",
        ),
        (
            "1f876365.meta",
            "02200928000000000000000000000000220000000f01bf0df704c00d0180060f\
             070504f4010000c10df904000a00e70c236f3456d208",
        ),
        (
            "10.T",
            "424d2d4564312e332d574b0031ff0d1a35460bb1000600000048000600000051\
             0007006f00b800080075005b000b00080077000d006f00d7000e0075001f000e\
             000000270117007500080019007500c3001900750005001a0075004a001b0000",
        ),
    ];
    for (name, h) in cases {
        let b = hex(h);
        assert_eq!(*OCTET_STREAM, detect(&b, Some(name)), "{name}");
        assert_eq!(*OCTET_STREAM, detect_with_type(&b, "text/plain"), "{name}");
    }
}

/// Shaped like real BinEdit .pod archives: entry count, comment, 40-byte
/// directory entries, indexed pixels.
fn terminal_reality_pod() -> Vec<u8> {
    let mut bb = vec![0u8; 16384];
    let entries = 48usize;
    bb[..4].copy_from_slice(&(entries as i32).to_le_bytes());
    let comment = b"Compiled by BinEdit Version 2.2.8 }";
    bb[4..4 + comment.len()].copy_from_slice(comment);
    let at = 4 + comment.len();
    bb[at..at + 3].copy_from_slice(&[0xA6, b'-', b')']);
    let mut pos = 0x54;
    let mut random = JavaRandom::new(5029);
    let mut offset = 0x54 + 40 * entries as i32;
    for i in 0..entries {
        let name = format!(
            "ART\\{:02}BF{:02}.{}",
            random.next_int_bound(100),
            i / 2,
            if i % 2 == 0 { "ACT" } else { "RAW" }
        );
        let mut padded = name.into_bytes();
        padded.resize(32, 0);
        let size: i32 = if i % 2 == 0 { 0x300 } else { 0x10000 };
        bb[pos..pos + 32].copy_from_slice(&padded);
        bb[pos + 32..pos + 36].copy_from_slice(&size.to_le_bytes());
        bb[pos + 36..pos + 40].copy_from_slice(&offset.to_le_bytes());
        pos += 40;
        offset += size;
    }
    while pos < bb.len() {
        let value = random.next_int_bound(256) as u8;
        let run = 1 + random.next_int_bound(24) as usize;
        for _ in 0..run {
            if pos >= bb.len() {
                break;
            }
            bb[pos] = value;
            pos += 1;
        }
    }
    bb
}

// Java: MimeDetectionTest#testTerminalRealityPodIsBinary
#[test]
fn test_terminal_reality_pod_is_binary() {
    let pod = terminal_reality_pod();
    assert_eq!(*OCTET_STREAM, detect(&pod, Some("Bulldog.pod")));
    assert_eq!(*OCTET_STREAM, detect_with_type(&pod, "text/plain"));
}

// Java: MimeDetectionTest#testTextGlobStillWinsForText
#[test]
fn test_text_glob_still_wins_for_text() {
    let latin = "The quick brown fox jumps over the lazy dog.\n";
    let cjk = "一丁七万三上下不与专 且世业东两 abc\n";
    let russian = "Съешь же ещё этих мягких французских.\n";
    let log = mt("text/x-log");
    let a = Some("a.txt");
    assert_eq!(*TEXT_PLAIN, detect(&utf16(&latin.repeat(20), false), a));
    assert_eq!(*TEXT_PLAIN, detect(&utf16(&latin.repeat(20), true), a));
    assert_eq!(*TEXT_PLAIN, detect(&utf16(&cjk.repeat(20), false), a));
    assert_eq!(*TEXT_PLAIN, detect(&utf16(&cjk.repeat(20), true), a));
    for be in [false, true] {
        assert_eq!(
            *TEXT_PLAIN,
            detect(&utf32(&latin.repeat(20), be), a),
            "{be}"
        );
        assert_eq!(*TEXT_PLAIN, detect(&utf32(&cjk.repeat(20), be), a), "{be}");
        assert_eq!(
            *TEXT_PLAIN,
            detect_with_type(&utf32(&russian.repeat(20), be), "text/plain"),
            "{be}"
        );
    }
    let russian20 = russian.repeat(20);
    let (cp1251, _, _) = encoding_rs::WINDOWS_1251.encode(&russian20);
    assert_eq!(*TEXT_PLAIN, detect(&cp1251, a));
    assert_eq!(
        log,
        detect(
            "\u{1b}[32mINFO\u{1b}[0m started\n".repeat(40).as_bytes(),
            Some("server.log")
        )
    );
    // a stray control byte per line stays under the binary threshold
    assert_eq!(
        log,
        detect(
            "2026-11-07 12:00:00 ok\0\n".repeat(40).as_bytes(),
            Some("server.log")
        )
    );
    // zero fill after the text, as a crashed or preallocated log leaves
    let mut zero_filled = "[Mon Oct 26 03:26:03 2015] [notice] SIGHUP received.\n"
        .repeat(18)
        .into_bytes();
    zero_filled.resize(8192, 0);
    assert_eq!(log, detect(&zero_filled, Some("error_log.log")));
    assert_eq!(*TEXT_PLAIN, detect(&zero_filled, None));
}

// Java: MimeDetectionTest#testUtf8BomBeforeBinaryMagic
#[test]
fn test_utf8_bom_before_binary_magic() {
    let d = |h: &str| detect(&hex(&format!("efbbbf{h}")), None);
    assert_eq!(
        mt("image/jpeg"),
        d("ffd8ffe000104a46494600010101004800480000ffdb004300080606")
    );
    assert_eq!(
        mt("image/png"),
        d("89504e470d0a1a0a0000000d4948445200000710000004b008060000")
    );
    assert_eq!(
        mt("audio/mpeg"),
        d("49443303000000001f76434f4d4d0000001e000000646575007777")
    );
    assert_eq!(
        mt("image/gif"),
        d("4749463839610a000a00f70000000000800000008000808000000080")
    );
    assert_eq!(
        *APPLICATION_ZIP,
        d("504b03041400000008001c3f364d479244b25801000000a3d4b2")
    );
    // text that merely starts with a magic string stays text
    assert_eq!(
        *TEXT_PLAIN,
        detect(
            "\u{feff}ID3 tags hold the title and artist.\n".as_bytes(),
            None
        )
    );
    assert_eq!(
        *TEXT_PLAIN,
        detect(
            "\u{feff}GIF89a is the animated variant.\n".as_bytes(),
            Some("notes.txt")
        )
    );
}

// Java: MimeDetectionTest#testXulByContent
#[test]
fn test_xul_by_content() {
    let xul = mt("application/vnd.mozilla.xul+xml");
    let ns = "http://www.mozilla.org/keymaster/gatekeeper/there.is.only.xul";
    let plain = format!("<?xml version=\"1.0\"?><window xmlns=\"{ns}\"/>");
    // the root's attribute entity stops the root-element sniff
    let entity_in_root = format!(
        "<?xml version=\"1.0\"?>\n<!DOCTYPE wizard [<!ENTITY % d SYSTEM \
         \"chrome://a/b.dtd\"> %d;]>\n<wizard title=\"&wizard.title;\" xmlns=\"{ns}\"/>"
    );
    let no_declaration = format!("<window title=\"t\" xmlns=\"{ns}\"/>");
    for doc in [&plain, &entity_in_root, &no_declaration] {
        assert_eq!(xul, detect(doc.as_bytes(), None), "{doc}");
        assert_eq!(xul, detect(doc.as_bytes(), Some("attachment.xml")), "{doc}");
    }
    // mentioning the namespace is not enough
    let mention = format!("document.createElementNS(\"{ns}\", \"label\");");
    assert_eq!(*TEXT_PLAIN, detect(mention.as_bytes(), None));
    let bindings = format!(
        "<?xml version=\"1.0\"?><bindings xmlns=\"http://www.mozilla.org/xbl\" \
         xmlns:xul=\"{ns}\"/>"
    );
    assert_eq!(*APPLICATION_XML, detect(bindings.as_bytes(), None));
}

// Java: MimeDetectionTest#testRustVersusRlsServices
#[test]
fn test_rust_versus_rls_services() {
    let rust = mt("text/x-rust");
    let rls = mt("application/rls-services+xml");
    assert_eq!(rust, detect(b"fn main() {}\n", Some("main.rs")));
    assert_eq!(
        rust,
        detect(b"// Licensed to the ASF\nfn main() {}\n", Some("main.rs"))
    );
    let rls_xml = b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
        <rls-services xmlns=\"urn:ietf:params:xml:ns:rls-services\">\
        <service uri=\"sip:friends@example.com\"/></rls-services>";
    assert_eq!(rls, detect(rls_xml, Some("services.rs")));
    assert_eq!(rls, detect(rls_xml, None));
    let png = [
        0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', 0, 0, 0, 0,
    ];
    assert_eq!(mt("image/png"), detect(&png, Some("main.rs")));
}

// Java: MimeDetectionTest#testDetectionWithoutContent
#[test]
fn test_detection_without_content() {
    test_url_without_content("text/html", "test.html");
    test_url_without_content("text/html", "http://test.com/test.html");
    test_url_without_content("text/plain", "http://test.com/test.txt");
    // a server-side script name says nothing about an http response
    test_url_without_content("application/octet-stream", "http://test.com/test.php");
    test_url_without_content("application/octet-stream", "http://test.com/test.cgi");
    test_url_without_content("application/octet-stream", "http://test.com/test.jsp");
    // other protocols: probably not interpreted
    test_url_without_content("text/x-php", "ftp://test.com/test.php");
}

// Java: MimeDetectionTest#testByteOrderMark
#[test]
fn test_byte_order_mark() {
    assert_detected(&TEXT_PLAIN, &utf16("\u{feff}test", false));
    assert_detected(&TEXT_PLAIN, &utf16("\u{feff}test", true));
    assert_detected(&TEXT_PLAIN, "\u{feff}test".as_bytes());
}

// Java: MimeDetectionTest#testRFC822WithBOM
#[test]
fn test_rfc822_with_bom() {
    let header = "From: blah <blah@blah.com>\r\nReceived: Friday, January 24, 2020 3:24 PM\r\n\
                  To: someone@somewhere.com\r\nCc: someone-else@other.com\r\n\
                  Subject: Received\r\n";
    let rfc822 = mt("message/rfc822");
    assert_detected(&rfc822, header.as_bytes());
    let mut with_bom = vec![0xEF, 0xBB, 0xBF];
    with_bom.extend_from_slice(header.as_bytes());
    assert_detected(&rfc822, &with_bom);
}

// Java: MimeDetectionTest#testSuperTypes
#[test]
fn test_super_types() {
    let registry = mime_types().get_media_type_registry();
    let spec = |a: &str, b: &MediaType| registry.is_specialization_of(&mt(a), b);
    assert!(spec("text/something; charset=UTF-8", &mt("text/something")));
    assert!(spec("text/something; charset=UTF-8", &TEXT_PLAIN));
    assert!(spec("text/something; charset=UTF-8", &OCTET_STREAM));
    assert!(spec("text/something", &TEXT_PLAIN));
    assert!(spec("application/something+xml", &APPLICATION_XML));
    assert!(spec("application/something+zip", &APPLICATION_ZIP));
    assert!(registry.is_specialization_of(&APPLICATION_XML, &TEXT_PLAIN));
    assert!(spec("application/vnd.apple.iwork", &APPLICATION_ZIP));
    assert!(spec("application/json", &TEXT_PLAIN));
}

// Java: MimeDetectionTest#testEmptyDocument
#[test]
fn test_empty_document() {
    assert_detected(&OCTET_STREAM, &[]);
    assert_eq!(*TEXT_PLAIN, detect(&[], Some("test.txt")));
    assert_eq!(*TEXT_PLAIN, detect_with_type(&[], "text/plain"));
}

// Java: MimeDetectionTest#testNotXML
#[test]
fn test_not_xml() {
    assert_detected(&TEXT_PLAIN, b"<!-- test -->");
}

// Java: MimeDetectionTest#testMimeMagicStability
#[test]
fn test_mime_magic_stability() {
    for _ in 0..100 {
        test_file("application/vnd.ms-excel", "test.xls");
    }
}

// Java: MimeDetectionTest#testMimeMagicClashSamePriority (default types plus
// the test class path's custom-mimetypes.xml)
#[test]
fn test_mime_magic_clash_same_priority() {
    let hello = b"Hello, World!";
    let named = |name: &str| {
        let mut m = Metadata::new();
        m.set(&tika_core_properties::RESOURCE_NAME_KEY, name);
        detect_in(&WITH_CUSTOM, hello, &mut m)
    };
    // With a filename, picks the right one
    assert_eq!(mt("hello/world-file"), named("test.hello.world"));
    assert_eq!(mt("hello/x-world-hello"), named("test.x-hello-world"));
    // Without, goes for the one that sorts last
    assert_eq!(mt("hello/x-world-hello"), named("testingTESTINGtesting"));
}

// Java: MimeDetectionTest#testPNGWithSomeEmlHeaders
#[test]
fn test_png_with_some_eml_headers() {
    test_file("image/png", "test-pngNotEml.bin");
}

// Java: MimeDetectionTest#testLyingDeclaredLengthDoesNotTruncateMagic
#[test]
fn test_lying_declared_length_does_not_truncate_magic() {
    let pdf = b"%PDF-1.4\nsome pdf content".to_vec();
    let mut metadata = Metadata::new();
    // an under-declared Content-Length must not shrink the magic read
    metadata.set(&http_headers::CONTENT_LENGTH, "2");
    let mut tis =
        TikaInputStream::from_stream(ByteArrayInputStream::new(pdf), None, Some(&metadata));
    let t = mime_types()
        .detect(Some(&mut tis), &mut metadata, &ParseContext::new())
        .unwrap();
    assert_eq!(mt("application/pdf"), t);
}

// Java: MimeDetectionTest#testTextHeaderOnBinaryBodyIsNotText
#[test]
fn test_text_header_on_binary_body_is_not_text() {
    // BSB/KAP chart: text header lines, then 0x1A 0x00 and raster bytes
    let mut header = String::from("VER/2.0\r\nBSB/NA=Mallorca,NU=1\r\n");
    let mut i = 0;
    while header.len() < 1900 {
        header.push_str(&format!(
            "RGB/{i},{},{},{}\r\n",
            i * 7 % 256,
            i * 13 % 256,
            i * 3 % 256
        ));
        i += 1;
    }
    let text = header.into_bytes();
    let mut raster = vec![0u8; 4000];
    JavaRandom::new(42).next_bytes(&mut raster);
    let mut kap = text.clone();
    kap.extend_from_slice(&[0x1A, 0]);
    kap.extend_from_slice(&raster);
    let detector = DefaultDetector::new();
    let run = |bytes: &[u8]| {
        let mut tis = TikaInputStream::from_bytes(bytes.to_vec());
        detector
            .detect(Some(&mut tis), &mut Metadata::new(), &ParseContext::new())
            .unwrap()
    };
    assert_eq!(*OCTET_STREAM, run(&kap));
    assert_eq!(*TEXT_PLAIN, run(&text));
}
