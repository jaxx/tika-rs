// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/detect/MagicDetectorTest.java`.
//! - `matches(null)` in `testMatchesByteArrayRegEx` is n/a (no null slice).

mod common;

use std::io::{self, Read};
use std::sync::Arc;

use common::panic_msg;
use tika_core::detect::{DefaultDetector, Detector, MagicDetector};
use tika_core::io::TikaInputStream;
use tika_core::java::io::InputStream;
use tika_core::metadata::Metadata;
use tika_core::mime::{MediaType, OCTET_STREAM};
use tika_core::parser::ParseContext;

fn mt(t: &str, s: &str) -> MediaType {
    MediaType::new(t, s)
}

fn detect(detector: &dyn Detector, tis: Option<&mut TikaInputStream>) -> MediaType {
    detector
        .detect(tis, &mut Metadata::new(), &ParseContext::new())
        .unwrap()
}

fn assert_detect(detector: &dyn Detector, expected: &MediaType, data: &[u8]) {
    let mut tis = TikaInputStream::from_bytes(data.to_vec());
    assert_eq!(
        *expected,
        detect(detector, Some(&mut tis)),
        "data {:?}",
        String::from_utf8_lossy(data)
    );
    // the stream has been reset
    for &b in data {
        assert_eq!(Some(b), tis.read_byte().unwrap());
    }
    assert_eq!(None, tis.read_byte().unwrap());
}

fn assert_detect_str(detector: &dyn Detector, expected: &MediaType, data: &str) {
    assert_detect(detector, expected, data.as_bytes());
}

/// Never reads more than `len - 10` of a request longer than 10 bytes.
struct RestrictiveInputStream {
    data: Vec<u8>,
    pos: usize,
}

impl Read for RestrictiveInputStream {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let len = if b.len() > 10 { b.len() - 10 } else { b.len() };
        let n = len.min(self.data.len() - self.pos);
        b[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

impl InputStream for RestrictiveInputStream {}

const PDF_RANGE: &str = "0        10        20        30        40        50        6\
                         0        70        80        90        100       110       1\
                         20       130       140";

// Java: MagicDetectorTest#testDetectNull
#[test]
fn test_detect_null() {
    let detector = MagicDetector::new(mt("text", "html"), b"<html");
    assert_eq!(*OCTET_STREAM, detect(&detector, None));
}

// Java: MagicDetectorTest#testDetectSimple
#[test]
fn test_detect_simple() {
    let html = mt("text", "html");
    let detector = MagicDetector::new(html.clone(), b"<html");
    assert_detect_str(&detector, &html, "<html");
    assert_detect_str(&detector, &html, "<html><head/><body/></html>");
    assert_detect_str(&detector, &OCTET_STREAM, "<HTML");
    assert_detect_str(&detector, &OCTET_STREAM, "<?xml?><html");
    assert_detect_str(&detector, &OCTET_STREAM, " <html");
    assert_detect_str(&detector, &OCTET_STREAM, "");
}

// Java: MagicDetectorTest#testParseStringEscapes
#[test]
fn test_parse_string_escapes() {
    let t = mt("text", "x-test");
    let detector = MagicDetector::parse(
        t.clone(),
        "string",
        Some("0"),
        Some(r#"a\ b\tc\"\\\x41\101"#),
        None,
    );
    assert_detect_str(&detector, &t, "a b\tc\"\\AA");
    assert_detect_str(&detector, &OCTET_STREAM, "a\u{0} b\tc\"\\AA");
}

// Java: MagicDetectorTest#testDetectOffsetRange
#[test]
fn test_detect_offset_range() {
    let html = mt("text", "html");
    let detector = MagicDetector::with_mask(html.clone(), b"<html", None, 0, 64);
    assert_detect_str(&detector, &html, "<html");
    assert_detect_str(&detector, &html, "<html><head/><body/></html>");
    assert_detect_str(&detector, &html, "<?xml?><html/>");
    assert_detect_str(&detector, &html, "\n    <html");
    assert_detect_str(&detector, &html, "\u{0}<html");
    assert_detect_str(&detector, &OCTET_STREAM, "<htm");
    assert_detect_str(&detector, &OCTET_STREAM, " html");
    assert_detect_str(&detector, &OCTET_STREAM, "<HTML");
    let pad = "0........1.........2.........3.........4.........5.........6";
    assert_detect_str(&detector, &html, &format!("{pad}1234<html"));
    assert_detect_str(&detector, &OCTET_STREAM, &format!("{pad}12345<html"));
    assert_detect_str(&detector, &OCTET_STREAM, "");
}

// Java: MagicDetectorTest#testDetectMask
#[test]
fn test_detect_mask() {
    let html = mt("text", "html");
    let up = 0xdf;
    let detector =
        MagicDetector::with_mask(html.clone(), b"<HTML", Some(&[0xff, up, up, up, up]), 0, 64);
    assert_detect_str(&detector, &html, "<html");
    assert_detect_str(&detector, &html, "<HTML><head/><body/></html>");
    assert_detect_str(&detector, &html, "<?xml?><HtMl/>");
    assert_detect_str(&detector, &html, "\n    <html");
    assert_detect_str(&detector, &html, "\u{0}<HTML");
    assert_detect_str(&detector, &OCTET_STREAM, "<htm");
    assert_detect_str(&detector, &OCTET_STREAM, " html");
    let pad = "0        1         2         3         4         5         6";
    assert_detect_str(&detector, &html, &format!("{pad}1234<html"));
    assert_detect_str(&detector, &OCTET_STREAM, &format!("{pad}12345<html"));
    assert_detect_str(&detector, &OCTET_STREAM, "");
}

fn pdf_regex() -> MagicDetector {
    MagicDetector::with_regex(
        mt("application", "pdf"),
        br"(?s)\A.{0,144}%PDF-",
        None,
        true,
        0,
        0,
    )
}

// Java: MagicDetectorTest#testDetectRegExPDF
#[test]
fn test_detect_reg_ex_pdf() {
    let pdf = mt("application", "pdf");
    let detector = pdf_regex();
    assert_detect_str(&detector, &pdf, "%PDF-1.0");
    assert_detect_str(&detector, &pdf, &format!("{PDF_RANGE}34%PDF-1.0"));
    assert_detect_str(&detector, &OCTET_STREAM, &format!("{PDF_RANGE}345%PDF-1.0"));
    assert_detect_str(&detector, &OCTET_STREAM, "");
}

const XHTML_PATTERN: &str =
    r#"(?s)\x3chtml xmlns="http://www\.w3\.org/1999/xhtml".*\x3ctitle\x3e.*\x3c/title\x3e"#;

// Java: MagicDetectorTest#testDetectRegExGreedy
#[test]
fn test_detect_reg_ex_greedy() {
    let xhtml = mt("application", "xhtml+xml");
    let detector =
        MagicDetector::with_regex(xhtml.clone(), XHTML_PATTERN.as_bytes(), None, true, 0, 8192);
    assert_detect_str(
        &detector,
        &xhtml,
        "<html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>XHTML test document</title></head>",
    );
}

// Java: MagicDetectorTest#testDetectRegExOptions
#[test]
fn test_detect_reg_ex_options() {
    let pattern = r#"(?s)\A.{0,1024}\x3c\!(?:DOCTYPE|doctype) (?:HTML|html) (?:PUBLIC|public) "-//.{1,16}//(?:DTD|dtd) .{0,64}(?:HTML|html) 4\.01"#;
    let tail = "\"http://www.w3.org/TR/html4/strict.dtd\"><HTML><HEAD><TITLE>HTML document</TITLE></HEAD><BODY><P>Hello world!</BODY></HTML>";
    let data = format!("<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 4.01//EN\"{tail}");
    let data1 = format!("<!DOCTYPE html PUBLIC \"-//W3C//dtd html 4.01//EN\"{tail}");
    let data2 = format!("<!DoCtYpE hTmL pUbLiC \"-//W3C//dTd HtMl 4.01//EN\"{tail}");
    let html = mt("text", "html");
    let detector = MagicDetector::with_regex(html.clone(), pattern.as_bytes(), None, true, 0, 0);
    assert_detect_str(&detector, &html, &data);
    assert_detect_str(&detector, &html, &data1);
    assert_detect_str(&detector, &OCTET_STREAM, &data2);
}

fn restrictive(data: &[u8]) -> TikaInputStream {
    TikaInputStream::get(RestrictiveInputStream {
        data: data.to_vec(),
        pos: 0,
    })
}

// Java: MagicDetectorTest#testDetectStreamReadProblems
#[test]
fn test_detect_stream_read_problems() {
    let data = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let test_mt = mt("application", "test");
    let detector = MagicDetector::with_regex(test_mt.clone(), data, None, false, 0, 0);
    let mut tis = restrictive(data);
    assert_eq!(test_mt, detect(&detector, Some(&mut tis)));
}

// Java: MagicDetectorTest#testDetectApplicationEnviHdr
#[test]
fn test_detect_application_envi_hdr() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/detect/ang20150420t182050_corr_v1e_img.hdr");
    let data = std::fs::read(path).unwrap();
    let test_mt = mt("application", "envi.hdr");
    let detector = MagicDetector::with_regex(test_mt.clone(), &data, None, false, 0, 0);
    let mut tis = restrictive(&data);
    assert_eq!(test_mt, detect(&detector, Some(&mut tis)));
}

fn utf16(s: &str, little: bool) -> Vec<u8> {
    s.encode_utf16()
        .flat_map(|u| {
            if little {
                u.to_le_bytes()
            } else {
                u.to_be_bytes()
            }
        })
        .collect()
}

// Java: MagicDetectorTest#testDetectString
#[test]
fn test_detect_string() {
    let data = "abcdEFGhijklmnoPQRstuvwxyz0123456789";
    let test_mt = mt("application", "test");
    let parse =
        |t: &str, v: &str| MagicDetector::parse(test_mt.clone(), t, Some("0:20"), Some(v), None);
    assert_detect(&parse("string", "abcd"), &test_mt, data.as_bytes());
    assert_detect(&parse("string", "cdEFGh"), &test_mt, data.as_bytes());
    assert_detect(&parse("unicodeLE", "cdEFGh"), &test_mt, &utf16(data, true));
    assert_detect(&parse("unicodeBE", "cdEFGh"), &test_mt, &utf16(data, false));
    assert_detect(
        &parse("stringignorecase", "BcDeFgHiJKlm"),
        &test_mt,
        data.as_bytes(),
    );
}

// Java: MagicDetectorTest#testMatchesByteArrayRegEx
#[test]
fn test_matches_byte_array_reg_ex() {
    let detector = pdf_regex();
    assert!(detector.matches(b"%PDF-1.0"));
    assert!(detector.matches(format!("{PDF_RANGE}34%PDF-1.0").as_bytes()));
    assert!(!detector.matches(format!("{PDF_RANGE}345%PDF-1.0").as_bytes()));
    assert!(!detector.matches(b""));
    let ranged = MagicDetector::with_regex(
        mt("application", "xhtml+xml"),
        XHTML_PATTERN.as_bytes(),
        None,
        true,
        0,
        8192,
    );
    assert!(ranged.matches(
        b"<html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>XHTML test document</title></head>"
    ));
    assert!(!ranged.matches(b"<html><head><title>no namespace</title></head>"));
}

// Java: MagicDetectorTest#testRegExDetectorRepeatedCallsStable
#[test]
fn test_reg_ex_detector_repeated_calls_stable() {
    let html = mt("text", "html");
    let pattern = r"(?s)\A.{0,1024}\x3c\!(?:DOCTYPE|doctype) (?:HTML|html) ";
    let detector = MagicDetector::with_regex(html.clone(), pattern.as_bytes(), None, true, 0, 0);
    let matching = b"<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 4.01//EN\">";
    let no_match = b"<html><head><title>plain</title></head>";
    for i in 0..100 {
        assert!(
            detector.matches(matching),
            "matches() changed on iteration {i}"
        );
        assert!(
            !detector.matches(no_match),
            "matches() changed on iteration {i}"
        );
        assert_detect(&detector, &html, matching);
        assert_detect(&detector, &OCTET_STREAM, no_match);
    }
}

// Java: MagicDetectorTest#testRegExDetectorConcurrent
#[test]
fn test_reg_ex_detector_concurrent() {
    let pdf = mt("application", "pdf");
    let detector = Arc::new(pdf_regex());
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let (detector, pdf) = (detector.clone(), pdf.clone());
            std::thread::spawn(move || {
                for _ in 0..200 {
                    assert!(detector.matches(b"%PDF-1.4\nsome trailing content"));
                    assert!(!detector.matches(b"not a pdf at all"));
                    let mut tis =
                        TikaInputStream::from_bytes(b"%PDF-1.4\nsome trailing content".to_vec());
                    assert_eq!(pdf, detect(detector.as_ref(), Some(&mut tis)));
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
}

// ---- extra (not in Java) ----

#[test]
fn numeric_types_decode_like_java() {
    let t = mt("application", "x-num");
    let parse = |ty: &str, v: &str| MagicDetector::parse(t.clone(), ty, None, Some(v), None);
    assert_detect(&parse("little16", "0x1234"), &t, &[0x34, 0x12]);
    assert_detect(&parse("host16", "0x1234"), &t, &[0x34, 0x12]);
    assert_detect(&parse("big16", "0x1234"), &t, &[0x12, 0x34]);
    assert_detect(&parse("big16", "0377"), &t, &[0x00, 0xFF]); // octal without 0x
    assert_detect(
        &parse("little32", "0xcafebabe"),
        &t,
        &[0xBE, 0xBA, 0xFE, 0xCA],
    );
    assert_detect(&parse("big32", "0xcafebabe"), &t, &[0xCA, 0xFE, 0xBA, 0xBE]);
    assert_detect(&parse("byte", "0xAB"), &t, b"AB"); // Java: the text's UTF-8 bytes
    assert_detect(&parse("string", "0x4142"), &t, b"AB");
    assert_detect(&parse("string", r"\377\200"), &t, &[0xFF, 0x80]);
}

#[test]
fn unicode_le_keeps_the_sign_extended_octal_quirk() {
    // Short.decode("0200").byteValue() is -128; write(int) makes it U+FF80
    let t = mt("application", "x-q");
    let d = MagicDetector::parse(t.clone(), "unicodeLE", None, Some(r"\200"), None);
    assert_detect(&d, &t, &[0x80, 0xFF]);
}

#[test]
fn bad_input_panics_like_java() {
    let t = || mt("application", "x");
    assert_eq!(
        "For input string: \"x\"",
        panic_msg(|| MagicDetector::parse(t(), "string", Some("x"), Some("a"), None))
    );
    assert_eq!(
        "For input string: \"8\" under radix 8",
        panic_msg(|| MagicDetector::parse(t(), "string", None, Some(r"\8"), None))
    );
    assert_eq!(
        "Magic match pattern is null",
        panic_msg(|| MagicDetector::parse(t(), "nonsense", None, Some("a"), None))
    );
    assert_eq!(
        "Invalid offset range: [5,4]",
        panic_msg(|| MagicDetector::with_mask(t(), b"a", None, 5, 4))
    );
    assert!(panic_msg(|| MagicDetector::with_regex(t(), b"(a", None, true, 0, 0)).contains("(a"));
}

#[test]
fn display_matches_java_to_string() {
    let d = MagicDetector::with_mask(mt("text", "html"), b"<H", Some(&[0xff, 0xdf]), 0, 0);
    assert_eq!(
        "Magic Detection for text/html looking for 2 bytes = [60, 72] mask = [-1, -33]",
        d.to_string()
    );
}

#[test]
fn regex_sees_bytes_as_latin1() {
    let t = mt("image", "x-test");
    // a high byte as \xFF; ISO-8859-1 whitespace (0x85, 0xA0) is not \s
    let d = MagicDetector::parse(t.clone(), "regex", Some("0"), Some(r"\\xFF\\s"), None);
    assert!(d.matches(&[0xFF, b' ']));
    assert!(!d.matches(&[0xFF, 0xA0]));
    assert!(!d.matches(&[0xFF, 0x85]));
    let dot = MagicDetector::parse(t, "regex", Some("0"), Some("a.b"), None);
    assert!(dot.matches(b"a\xE9b"));
    assert!(!dot.matches(b"a\rb"), "no DOTALL: '.' stops at \\r");
    assert!(!dot.matches(b"a\x85b"), "nor at U+0085");
}

/// Every `type="regex"` magic in `tika-mimetypes.xml` compiles.
#[test]
fn every_regex_magic_in_tika_mimetypes_compiles() {
    let xml = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/tika-mimetypes.xml"),
    )
    .unwrap();
    let mut count = 0;
    let mut rest = xml.as_str();
    while let Some(start) = rest.find("<match ") {
        rest = &rest[start + 7..];
        // the element ends at the first '>' outside quotes
        let mut in_quotes = false;
        let end = rest
            .char_indices()
            .find(|&(_, c)| {
                if c == '"' {
                    in_quotes = !in_quotes;
                }
                c == '>' && !in_quotes
            })
            .map(|(i, _)| i)
            .unwrap();
        let attrs = attributes(&rest[..end]);
        if attrs.iter().any(|(k, v)| k == "type" && v == "regex") {
            let get = |name: &str| {
                attrs
                    .iter()
                    .find(|(k, _)| k == name)
                    .map(|(_, v)| v.as_str())
            };
            let d = MagicDetector::parse(
                mt("application", "x"),
                "regex",
                get("offset"),
                get("value"),
                get("mask"),
            );
            assert!(!d.matches(b""), "{:?}", get("value"));
            count += 1;
        }
    }
    assert!(count >= 70, "found {count}");
}

fn attributes(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(eq) = rest.find("=\"") {
        let key = rest[..eq]
            .trim()
            .rsplit(char::is_whitespace)
            .next()
            .unwrap()
            .to_string();
        let after = &rest[eq + 2..];
        let close = after.find('"').unwrap();
        out.push((key, unescape(&after[..close])));
        rest = &after[close + 1..];
    }
    out
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

// Java: MagicDetectorTest#testBZ2Detection
#[test]
fn test_bz2_detection() {
    let detector = DefaultDetector::new();
    for bz2 in [
        "bzip2-8-file.txt.bz2",
        "empty-file.txt.bz2",
        "lbzip2-8-file.txt.bz2",
        "small-file.txt.bz2",
        "test-file-1.csv.bz2",
        "test-file-2.csv.bz2",
    ] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/detect/bz2")
            .join(bz2);
        let mut tis = TikaInputStream::from_bytes(std::fs::read(path).unwrap());
        let t = detector
            .detect(Some(&mut tis), &mut Metadata::new(), &ParseContext::new())
            .unwrap();
        assert_eq!("application/x-bzip2", t.to_string(), "{bz2}");
    }
}
