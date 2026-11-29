// SPDX-License-Identifier: Apache-2.0

//! Port of `HtmlEncodingDetectorTest`.

use tika_core::detect::EncodingDetector;
use tika_core::io::TikaInputStream;
use tika_core::java::nio::charset::Charset;
use tika_core::metadata::Metadata;
use tika_core::parser::ParseContext;
use tika_encoding_detector_html::HtmlEncodingDetector;

fn cs(name: &str) -> Charset {
    Charset::for_name(name).unwrap()
}

fn detect_charset(html: &str) -> Option<Charset> {
    let mut tis = TikaInputStream::from_bytes(html.as_bytes().to_vec());
    let results = HtmlEncodingDetector::new()
        .detect(
            Some(&mut tis),
            &mut Metadata::new(),
            &mut ParseContext::new(),
        )
        .unwrap();
    results.first().map(|r| r.get_charset())
}

fn assert_charset(html: &str, charset: Charset) {
    assert_eq!(
        Some(charset),
        detect_charset(html),
        "{html} should be detected as {charset:?}"
    );
}

fn assert_windows1252(html: &str) {
    assert_charset(html, cs("WINDOWS-1252"));
}

// Java: HtmlEncodingDetectorTest#basic
#[test]
fn basic() {
    assert_windows1252("<meta charset='WINDOWS-1252'>");
}

// Java: HtmlEncodingDetectorTest#utf16
#[test]
fn utf16() {
    for label in ["UTF-16BE", "utf-16le", "UTF-32", "utf-32be"] {
        assert_charset(&format!("<meta charset='{label}'>"), cs("UTF-8"));
    }
    assert_charset(
        "<meta http-equiv='content-type' content='text/html; charset=UTF-16LE'>",
        cs("UTF-8"),
    );
}

// Java: HtmlEncodingDetectorTest#xUserDefined
#[test]
fn x_user_defined() {
    assert_windows1252("<meta charset='x-user-defined'>");
}

// Java: HtmlEncodingDetectorTest#iso88591IsWindows1252
#[test]
fn iso88591_is_windows1252() {
    assert_windows1252("<meta charset='iso-8859-1'>");
}

// Java: HtmlEncodingDetectorTest#usAsciiIsWindows1252
#[test]
fn us_ascii_is_windows1252() {
    assert_windows1252("<meta charset='us-ascii'>");
}

// Java: HtmlEncodingDetectorTest#iso88599IsWindows1254
#[test]
fn iso88599_is_windows1254() {
    assert_charset("<meta charset='iso-8859-9'>", cs("windows-1254"));
}

// Java: HtmlEncodingDetectorTest#tis620IsWindows874
#[test]
fn tis620_is_windows874() {
    assert_charset("<meta charset='tis-620'>", cs("windows-874"));
}

// Java: HtmlEncodingDetectorTest#gb2312IsGbk
#[test]
fn gb2312_is_gbk() {
    assert_charset("<meta charset='gb2312'>", cs("GBK"));
}

// Java: HtmlEncodingDetectorTest#ms932IsShiftJis
#[test]
fn ms932_is_shift_jis() {
    assert_charset("<meta charset='ms932'>", cs("Shift_JIS"));
}

// Java: HtmlEncodingDetectorTest#ms949IsXWindows949
#[test]
fn ms949_is_x_windows949() {
    assert_charset("<meta charset='ms949'>", cs("x-windows-949"));
    assert_charset("<meta charset='windows-949'>", cs("x-windows-949"));
}

// Java: HtmlEncodingDetectorTest#nakedUtf16IsUtf8
#[test]
fn naked_utf16_is_utf8() {
    assert_charset("<meta charset='utf-16'>", cs("UTF-8"));
}

// Java: HtmlEncodingDetectorTest#hebrewLabelIsIso88598
#[test]
fn hebrew_label_is_iso88598() {
    assert_charset("<meta charset='hebrew'>", cs("ISO-8859-8"));
}

// Java: HtmlEncodingDetectorTest#iso2022KrIsNotReplaced
#[test]
fn iso2022_kr_is_not_replaced() {
    assert_charset("<meta charset='iso-2022-kr'>", cs("ISO-2022-KR"));
}

// Java: HtmlEncodingDetectorTest#withSlash
#[test]
fn with_slash() {
    assert_windows1252("<meta/charset='WINDOWS-1252'>");
}

// Java: HtmlEncodingDetectorTest#insideTag
#[test]
#[ignore = "@Disabled in Java: until we do a full parse"]
fn inside_tag() {
    assert_windows1252(
        "<meta name='description'content='If I write charset=UTF-8 here, it doesnt mean the page is in UTF-8'/><meta charset='WINDOWS-1252'>",
    );
}

// Java: HtmlEncodingDetectorTest#missingAttribute
#[test]
#[ignore = "@Disabled in Java: until we do a full parse"]
fn missing_attribute() {
    assert_windows1252("<meta content='charset=UTF-8'><meta charset='WINDOWS-1252'>");
}

// Java: HtmlEncodingDetectorTest#insideSpecialTag
#[test]
#[ignore = "@Disabled in Java: until we do a full parse"]
fn inside_special_tag() {
    for b in ['?', '!', '/'] {
        assert_windows1252(&format!(
            "<{b}<meta charset='UTF-8'><meta charset='WINDOWS-1252'>"
        ));
    }
}

// Java: HtmlEncodingDetectorTest#spaceBeforeTag
#[test]
#[ignore = "@Disabled in Java: until we can prove this harms detection"]
fn space_before_tag() {
    assert_windows1252("< meta charset='UTF-8'><meta charset='WINDOWS-1252'>");
}

// Java: HtmlEncodingDetectorTest#invalidAttribute
#[test]
fn invalid_attribute() {
    assert_windows1252("<meta badcharset='UTF-8' charset='WINDOWS-1252'>");
}

// Java: HtmlEncodingDetectorTest#unmatchedQuote
#[test]
#[ignore = "@Disabled in Java: until we can prove this harms detection"]
fn unmatched_quote() {
    assert_windows1252(
        "<meta http-equiv='content-type' content='charset=\"UTF-8'><meta charset='WINDOWS-1252'>",
    );
}

// Java: HtmlEncodingDetectorTest#withCompactComment
#[test]
#[ignore = "@Disabled in Java: until we do a full parse"]
fn with_compact_comment() {
    assert_windows1252("<!--<meta charset='UTF-8'>--><!--><meta charset='WINDOWS-1252'>");
}
