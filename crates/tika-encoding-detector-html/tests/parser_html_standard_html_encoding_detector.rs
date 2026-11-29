// SPDX-License-Identifier: Apache-2.0

//! Port of `StandardHtmlEncodingDetectorTest`.

use std::io::{self, Read};

use tika_core::detect::{EncodingDetector, ResultType};
use tika_core::io::TikaInputStream;
use tika_core::java::io::InputStream;
use tika_core::java::nio::charset::Charset;
use tika_core::metadata::{Metadata, http_headers};
use tika_core::parser::ParseContext;
use tika_encoding_detector_html::charsetdetector::StandardHtmlEncodingDetector;
use tika_encoding_detector_html::charsetdetector::charsets::replacement_charset;

fn cs(name: &str) -> Charset {
    Charset::for_name(name).unwrap()
}

/// `html.getBytes(charset)` for the charsets the tests use: UTF-8, or a
/// Latin-1-like single-byte one (unmappable chars become `?`).
fn get_bytes(html: &str, charset: Option<Charset>) -> Vec<u8> {
    match charset {
        None => html.as_bytes().to_vec(),
        Some(c) if c.name() == "UTF-8" => html.as_bytes().to_vec(),
        Some(_) => html
            .chars()
            .map(|c| match u32::from(c) {
                n @ (0..=0x7F | 0xA0..=0xFF) => n as u8,
                _ => b'?',
            })
            .collect(),
    }
}

fn detect_with(
    tis: &mut TikaInputStream,
    metadata: &mut Metadata,
    detector: &StandardHtmlEncodingDetector,
) -> Option<Charset> {
    let results = detector
        .detect(Some(tis), metadata, &mut ParseContext::new())
        .unwrap();
    results.first().map(|r| r.get_charset())
}

fn assert_charset_with(
    html: &str,
    charset: Option<Charset>,
    metadata: &mut Metadata,
    detector: &StandardHtmlEncodingDetector,
) {
    let mut tis = TikaInputStream::from_bytes(get_bytes(html, charset));
    assert_eq!(
        charset,
        detect_with(&mut tis, metadata, detector),
        "{html} should be detected as {charset:?}"
    );
}

fn assert_charset(html: &str, charset: Option<Charset>) {
    assert_charset_with(
        html,
        charset,
        &mut Metadata::new(),
        &StandardHtmlEncodingDetector::new(),
    );
}

fn assert_windows1252(html: &str) {
    assert_charset(html, Some(cs("WINDOWS-1252")));
}

fn assert_stream(mut tis: TikaInputStream, charset: Option<Charset>) {
    let detected = detect_with(
        &mut tis,
        &mut Metadata::new(),
        &StandardHtmlEncodingDetector::new(),
    );
    assert_eq!(charset, detected);
}

/// The bytes of `html`, then a read that fails.
struct ThrowAfter {
    bytes: Vec<u8>,
    pos: usize,
}

impl Read for ThrowAfter {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos == self.bytes.len() {
            return Err(io::Error::other("test exception"));
        }
        let n = buf.len().min(self.bytes.len() - self.pos);
        buf[..n].copy_from_slice(&self.bytes[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

impl InputStream for ThrowAfter {}

fn throw_after(html: &str) -> TikaInputStream {
    TikaInputStream::get(ThrowAfter {
        bytes: html.as_bytes().to_vec(),
        pos: 0,
    })
}

// Java: StandardHtmlEncodingDetectorTest#basic
#[test]
fn basic() {
    assert_windows1252("<meta charset=WINDOWS-1252>");
}

// Java: StandardHtmlEncodingDetectorTest#quoted
#[test]
fn quoted() {
    assert_windows1252("<meta charset='WINDOWS-1252'>");
}

// Java: StandardHtmlEncodingDetectorTest#duplicateMeta
#[test]
fn duplicate_meta() {
    assert_windows1252("<meta charset='WINDOWS-1252'><meta charset='UTF-8'>");
}

// Java: StandardHtmlEncodingDetectorTest#duplicateAttribute
#[test]
fn duplicate_attribute() {
    assert_windows1252("<meta charset='WINDOWS-1252' charset='UTF-8'>");
}

// Java: StandardHtmlEncodingDetectorTest#invalidThenValid
#[test]
fn invalid_then_valid() {
    assert_charset("<meta charset=blah><meta charset=WINDOWS-1252>", None);
}

// Java: StandardHtmlEncodingDetectorTest#spacesInAttributes
#[test]
fn spaces_in_attributes() {
    assert_windows1252("<meta charset\x0C=  \t  WINDOWS-1252>");
}

// Java: StandardHtmlEncodingDetectorTest#httpEquiv
#[test]
fn http_equiv() {
    // quotes around the charset are allowed
    assert_windows1252(
        "<meta http-equiv='content-type' content='text/html; charset=\"WINDOWS-1252\"'>",
    );
    // the charset may be anywhere in the content attribute
    assert_windows1252("<meta content=' charset  =  WINDOWS-1252' http-equiv='content-type' >");
}

// Java: StandardHtmlEncodingDetectorTest#emptyAttributeEnd
#[test]
fn empty_attribute_end() {
    assert_windows1252("<meta charset=WINDOWS-1252 a>");
}

// Java: StandardHtmlEncodingDetectorTest#httpEquivDuplicateCharset
#[test]
fn http_equiv_duplicate_charset() {
    // the detection stops at the semicolon
    assert_windows1252(
        "<meta http-equiv='content-type' content='charset=WINDOWS-1252;charset=UTF-8'>",
    );
}

// Java: StandardHtmlEncodingDetectorTest#htmlFragment
#[test]
fn html_fragment() {
    assert_windows1252("<!doctype html><html class=nojs><head><meta charset='WINDOWS-1252'>");
}

// Java: StandardHtmlEncodingDetectorTest#veryBadHtml
#[test]
fn very_bad_html() {
    // garbage before the declaration does not confuse the parser
    assert_windows1252(
        "<< l \" == / '=x\n ><!--> < <x'/ <=> <meta/><meta><a x/><meta charset='WINDOWS-1252'>",
    );
}

// Java: StandardHtmlEncodingDetectorTest#specialTag
#[test]
fn special_tag() {
    // special tags cannot have arguments, any '>' ends them
    assert_windows1252("<? x='><meta charset='WINDOWS-1252'>");
}

// Java: StandardHtmlEncodingDetectorTest#longHtml
#[test]
fn long_html() {
    let mut sb = String::from("<!doctype html>\n<html>\n<head>\n<title>Hello world</title>\n");
    let repeated = "<meta x='y' />\n";
    let charset_meta = "<meta charset='windows-1252'>";
    while sb.len() + repeated.len() + charset_meta.len() < 1024 {
        sb.push_str(repeated);
    }
    sb.push_str(charset_meta);
    assert_windows1252(&sb);
}

// Java: StandardHtmlEncodingDetectorTest#tooLong
#[test]
fn too_long() {
    // 1 MB of NULs, then a meta: only the first bytes are prescanned
    let padded = "\0".repeat(1_000_000) + "<meta charset='windows-1252'>";
    assert_charset(&padded, None);
}

// Java: StandardHtmlEncodingDetectorTest#incompleteMeta
#[test]
fn incomplete_meta() {
    // missing '>' at the end
    assert_charset("<meta charset='WINDOWS-1252'", None);
}

// Java: StandardHtmlEncodingDetectorTest#charsetWithWhiteSpaces
#[test]
fn charset_with_white_spaces() {
    assert_windows1252("<meta charset='   \t\n  WINDOWS-1252 \t\n'>");
}

// Java: StandardHtmlEncodingDetectorTest#mixedCase
#[test]
fn mixed_case() {
    assert_windows1252("<mEtA chArsEt='WInDOWs-1252'>");
}

// Java: StandardHtmlEncodingDetectorTest#utf16
#[test]
fn utf16() {
    // "If charset is a UTF-16 encoding, then set charset to UTF-8."
    assert_charset("<meta charset='UTF-16BE'>", Some(cs("UTF-8")));
}

// Java: StandardHtmlEncodingDetectorTest#xUserDefined
#[test]
fn x_user_defined() {
    // "If charset is x-user-defined, then set charset to windows-1252."
    assert_windows1252("<meta charset='x-user-defined'>");
}

// Java: StandardHtmlEncodingDetectorTest#replacement
#[test]
fn replacement() {
    // several dangerous charsets are aliases of 'replacement' in the spec
    let tis = TikaInputStream::from_bytes(b"<meta charset='iso-2022-cn'>".to_vec());
    assert_stream(tis, Some(replacement_charset()));
}

// Java: StandardHtmlEncodingDetectorTest#iso88591
#[test]
fn iso88591() {
    // in the spec, iso-8859-1 is an alias for WINDOWS-1252
    assert_windows1252("<meta charset='iso-8859-1'>");
}

// Java: StandardHtmlEncodingDetectorTest#macintoshEncoding
#[test]
fn macintosh_encoding() {
    // Java has Mac Roman under the name x-MacRoman
    assert_charset("<meta charset='macintosh'>", Some(cs("x-MacRoman")));
}

// Java: StandardHtmlEncodingDetectorTest#bomIgnoredMetaWins
#[test]
fn bom_ignored_meta_wins() {
    // BOMs are BOMDetector's; the prescan still finds the meta
    assert_charset(
        "\u{feff}<meta charset='WINDOWS-1252'>",
        Some(cs("WINDOWS-1252")),
    );
}

// Java: StandardHtmlEncodingDetectorTest#withSlash
#[test]
fn with_slash() {
    assert_windows1252("<meta/charset='WINDOWS-1252'>");
}

// Java: StandardHtmlEncodingDetectorTest#insideDescription
#[test]
fn inside_description() {
    assert_windows1252(
        "<meta name='description'content='If I write charset=UTF-8 here, it doesnt mean the page is in UTF-8'/><meta charset='WINDOWS-1252'>",
    );
}

// Java: StandardHtmlEncodingDetectorTest#insideTag
#[test]
fn inside_tag() {
    assert_windows1252(
        "<tag attribute=\"<meta charset='UTF-8'>\" <meta charset='UTF-8' /><meta charset='WINDOWS-1252'>",
    );
}

// Java: StandardHtmlEncodingDetectorTest#missingAttribute
#[test]
fn missing_attribute() {
    // the first meta lacks http-equiv
    assert_windows1252("<meta content='charset=UTF-8'><meta charset='WINDOWS-1252'>");
}

// Java: StandardHtmlEncodingDetectorTest#insideSpecialTag
#[test]
fn inside_special_tag() {
    // content inside <?, <!, and </ is ignored
    for b in ['?', '!', '/'] {
        assert_windows1252(&format!(
            "<{b}<meta charset='UTF-8'><meta charset='WINDOWS-1252'>"
        ));
    }
}

// Java: StandardHtmlEncodingDetectorTest#spaceBeforeTag
#[test]
fn space_before_tag() {
    assert_windows1252("< meta charset='UTF-8'><meta charset='WINDOWS-1252'>");
}

// Java: StandardHtmlEncodingDetectorTest#invalidAttribute
#[test]
fn invalid_attribute() {
    assert_windows1252("<meta badcharset='UTF-8' charset='WINDOWS-1252'>");
}

// Java: StandardHtmlEncodingDetectorTest#unmatchedQuote
#[test]
fn unmatched_quote() {
    assert_windows1252(
        "<meta http-equiv='content-type' content='charset=\"UTF-8'><meta charset='WINDOWS-1252'>",
    );
}

// Java: StandardHtmlEncodingDetectorTest#realWorld
#[test]
fn real_world() {
    assert_windows1252(concat!(
        "<!DOCTYPE html>\n<html lang=\"fr\">\n<head>\n",
        "<script>(function(w,d,s,l,i){w[l]=w[l]||[];w[l].push({'gtm.start':\n",
        "\t\t\tnew Date().getTime(),event:'gtm.js'});var ",
        "f=d.getElementsByTagName(s)[0],\n",
        "\t\t\tj=d.createElement(s),dl=l!='dataLayer'?'&l='+l:'';j.async=true;j.src=\n",
        "\t\t\t'https://www.googletagmanager.com/gtm.js?id='+i+dl;",
        "f.parentNode.insertBefore(j,f);\n",
        "\t\t\t})(window,document,'script','dataLayer','GTM-PNX8H8X');</script>\n",
        "<title>Horaires Transilien 2018 - Lignes A B C D E H J K L N P R U</title>\n",
        "<meta name=\"description\" content=\"Consultez les horaires du Transilien en ",
        "temps réel. Lignes A et B du RER. Lignes C ",
        "D E H J K L N P R U du Transilien.\">\n",
        "<meta name=\"keywords\" content=\"horaires transilien\">\n",
        "<meta charset=\"windows-1252\">\n",
        "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n",
        "<meta name=\"robots\" content=\"follow, index\">\n<base hr",
    ));
}

// Java: StandardHtmlEncodingDetectorTest#withCompactComment
#[test]
fn with_compact_comment() {
    // <!--> is a valid comment
    assert_windows1252("<!--<meta charset='UTF-8'>--><!--><meta charset='WINDOWS-1252'>");
}

// Java: StandardHtmlEncodingDetectorTest#withCharsetInContentType
#[test]
fn with_charset_in_content_type() {
    let mut metadata = Metadata::new();
    metadata.set(&http_headers::CONTENT_TYPE, "text/html; Charset=ISO-8859-1");
    let detector = StandardHtmlEncodingDetector::new();
    // ISO-8859-1 is WINDOWS-1252, at the transport level too
    for html in [
        "",
        "<meta charset='UTF-8'>",
        "<meta http-equiv='content-type' content='charset=utf-8'>",
    ] {
        assert_charset_with(html, Some(cs("WINDOWS-1252")), &mut metadata, &detector);
    }
}

// Java: StandardHtmlEncodingDetectorTest#withCharsetInContentEncoding
#[test]
fn with_charset_in_content_encoding() {
    // without Content-Type, the charset is read from Content-Encoding
    let mut meta = Metadata::new();
    meta.set(&http_headers::CONTENT_ENCODING, "UTF-8");
    let mut tis = TikaInputStream::from_bytes(Vec::new());
    let results = StandardHtmlEncodingDetector::new()
        .detect(Some(&mut tis), &mut meta, &mut ParseContext::new())
        .unwrap();
    assert_eq!(1, results.len());
    assert_eq!(cs("UTF-8"), results[0].get_charset());
    assert_eq!(1.0, results[0].get_confidence());
    assert_eq!("UTF-8", results[0].get_label());
}

// Java: StandardHtmlEncodingDetectorTest#encodingResultFields
#[test]
fn encoding_result_fields() {
    let mut tis = TikaInputStream::from_bytes(b"<meta charset='UTF-8'>".to_vec());
    let results = StandardHtmlEncodingDetector::new()
        .detect(
            Some(&mut tis),
            &mut Metadata::new(),
            &mut ParseContext::new(),
        )
        .unwrap();
    assert_eq!(1, results.len());
    let result = &results[0];
    assert_eq!(cs("UTF-8"), result.get_charset());
    assert_eq!(1.0, result.get_confidence());
    assert_eq!("UTF-8", result.get_label());
    assert_eq!(ResultType::Declarative, result.get_result_type());
}

// Java: StandardHtmlEncodingDetectorTest#defaultMarkLimit
#[test]
fn default_mark_limit() {
    assert_eq!(65536, StandardHtmlEncodingDetector::new().get_mark_limit());
}

// Java: StandardHtmlEncodingDetectorTest#customMarkLimit
#[test]
fn custom_mark_limit() {
    let mut detector = StandardHtmlEncodingDetector::new();
    detector.set_mark_limit(100);
    assert_eq!(100, detector.get_mark_limit());
    // the meta starts at byte 80, but its value is cut at byte 100
    let html = "x".repeat(80) + "<meta charset='WINDOWS-1252'>";
    assert_charset_with(&html, None, &mut Metadata::new(), &detector);
}

// Java: StandardHtmlEncodingDetectorTest#throwResistance
#[test]
fn throw_resistance() {
    // the prescan returns as soon as it finds the charset, so a failure
    // after the declaration is not seen
    let w1252 = Some(cs("WINDOWS-1252"));
    assert_stream(throw_after("<meta charset='WINDOWS-1252'>"), w1252);
    assert_stream(
        throw_after("<meta charset='WINDOWS-1252'><some other tag"),
        w1252,
    );
    // a failure before the end of the meta ends the prescan unsuccessfully
    assert_stream(throw_after("<meta charset='WINDOWS-1252'"), None);
    // without a meta, a failure just ends the prescan
    for html in [
        "<",
        "<!",
        "<!doctype",
        "<!doctype html><html",
        "<!doctype html><html attr",
        "<!doctype html><html attr=",
        "<!doctype html><html attr=x",
        "<!doctype html><html attr='x",
    ] {
        assert_stream(throw_after(html), None);
    }
}

// Java: StandardHtmlEncodingDetectorTest#streamReset
#[test]
fn stream_reset() {
    let in_bytes = [0u8, 1, 2, 3, 4];
    let mut tis = TikaInputStream::from_bytes(in_bytes.to_vec());
    detect_with(
        &mut tis,
        &mut Metadata::new(),
        &StandardHtmlEncodingDetector::new(),
    );
    // the stream reads from the start again
    let mut out_bytes = [0u8; 5];
    tis.read_exact(&mut out_bytes).unwrap();
    assert_eq!(in_bytes, out_bytes);
}
