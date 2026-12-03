// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.html.HtmlParserTest`.

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use common::*;
use regex::Regex;
use tika_core::io::TikaInputStream;
use tika_core::java::io::ByteArrayInputStream;
use tika_core::java::nio::charset::Charset;
use tika_core::metadata::{
    Metadata, geographic, html, http_headers, office, tika_core_properties as tcp,
};
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{
    Attributes, BodyContentHandler, ContentHandler, HandlerType, SaxResult, TeeContentHandler,
    ToXmlContentHandler, WriteOutContentHandler,
};
use tika_parser_html::{HtmlMapper, IdentityHtmlMapper, JSoupParser, JSoupParserConfig};

/// `Pattern.matches(pattern, s)`: the whole of `s`.
fn matches(pattern: &str, s: &str) -> bool {
    Regex::new(&format!("^(?:{pattern})$")).unwrap().is_match(s)
}

/// `getBytes(charset)` for a single-byte or Unicode charset.
fn encode(s: &str, charset: &str) -> Vec<u8> {
    Charset::for_name(charset).unwrap().encode(s).unwrap()
}

/// A `DefaultHandler` keeping the start elements: `(localName, qName,
/// attributes)`.
#[derive(Default)]
struct Starts(Arc<Mutex<Vec<(String, String, Attributes)>>>);

impl ContentHandler for Starts {
    fn start_element(
        &mut self,
        _uri: &str,
        local: &str,
        q_name: &str,
        atts: &Attributes,
    ) -> SaxResult {
        self.0
            .lock()
            .unwrap()
            .push((local.to_string(), q_name.to_string(), atts.clone()));
        Ok(())
    }
}

/// `new JSoupParser().parse(bytes, handler, metadata, context)`.
fn parse_with(
    bytes: &[u8],
    handler: &mut dyn ContentHandler,
    metadata: &mut Metadata,
    context: &mut ParseContext,
) {
    jsoup_parser()
        .parse(
            &mut TikaInputStream::from_bytes(bytes.to_vec()),
            handler,
            metadata,
            context,
        )
        .unwrap();
}

/// The body text of `bytes` through `new JSoupParser()`.
fn body_text(bytes: &[u8], metadata: &mut Metadata) -> String {
    let mut handler = BodyContentHandler::default();
    parse_with(bytes, &mut handler, metadata, &mut ParseContext::new());
    handler.as_string()
}

/// `makeHtmlTransformer`: the serialized events. Java's JAXP transformer
/// writes XHTML-namespaced elements as XML (`<x/>` when empty), namespace
/// declarations before attributes.
fn transform(bytes: &[u8], metadata: &mut Metadata, context: &mut ParseContext) -> String {
    let mut handler = ToXmlContentHandler::new();
    parse_with(bytes, &mut handler, metadata, context);
    let xml = handler.as_string().replace(" />", "/>");
    Regex::new(r#"<html((?: [^>]*?)?) (xmlns="[^"]*")"#)
        .unwrap()
        .replace(&xml, "<html $2$1")
        .into_owned()
}

fn transform_html(html: &str) -> String {
    transform(
        html.as_bytes(),
        &mut Metadata::new(),
        &mut ParseContext::new(),
    )
}

// Java: HtmlParserTest#testParseAscii
#[test]
fn test_parse_ascii() {
    let mut metadata = Metadata::new();
    let starts = Starts::default();
    let links = Arc::clone(&starts.0);
    let body = BodyContentHandler::default();
    let mut tee = TeeContentHandler::new(vec![Box::new(body), Box::new(starts)]);
    jsoup_parser()
        .parse(
            &mut document_stream("testHTML.html"),
            &mut tee,
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap();
    let (mut href, mut name) = (String::new(), String::new());
    for (local, _, a) in links.lock().unwrap().iter() {
        if local == "a" {
            if let Some(h) = a.get_value_by_q_name("href") {
                href.push_str(h);
            } else if let Some(n) = a.get_value_by_q_name("name") {
                name.push_str(n);
            }
        }
    }
    assert_eq!(
        Some("Title : Test Indexation Html"),
        metadata.get(&*tcp::TITLE)
    );
    assert_eq!(Some("Tika Developers"), metadata.get(&*tcp::CREATOR));
    assert_eq!(
        Some("5"),
        metadata.get(&format!("{}refresh", html::PREFIX_HTML_META))
    );
    assert_eq!(Some("51.2312"), metadata.get(&*geographic::LATITUDE));
    assert_eq!(Some("-5.1987"), metadata.get(&*geographic::LONGITUDE));
    assert_eq!("http://www.apache.org/", href);
    assert_eq!("test-anchor", name);
    let content = tee.handlers()[0].as_string();
    assert!(content.contains("Test Indexation Html"));
    assert!(content.contains("Indexation du fichier"));
}

// Java: HtmlParserTest#XtestParseUTF8
#[test]
#[ignore = "Java: @Disabled, the file 'testXHTML_utf8.html' is not available for testing"]
fn xtest_parse_utf8() {
    let mut metadata = Metadata::new();
    let content = parse_to_string(&mut document_stream("testXHTML_utf8.html"), &mut metadata);
    assert!(content.contains("Title : Tilte with UTF-8 chars √∂√§√•"));
    assert!(content.contains("Content with UTF-8 chars"));
    assert!(content.contains("√•√§√∂"));
}

// Java: HtmlParserTest#testXhtmlParsing
#[test]
fn test_xhtml_parsing() {
    let mut metadata = Metadata::new();
    let content = parse_to_string(&mut document_stream("testXHTML.html"), &mut metadata);
    // can't specify charset because default differs between OS's
    assert!(
        metadata
            .get(&*http_headers::CONTENT_TYPE)
            .unwrap()
            .starts_with("application/xhtml+xml; charset=")
    );
    assert_eq!(Some("XHTML test document"), metadata.get(&*tcp::TITLE));
    assert_eq!(Some("Tika Developers"), metadata.get(&*tcp::CREATOR));
    assert_eq!(
        Some("5"),
        metadata.get(&format!("{}refresh", html::PREFIX_HTML_META))
    );
    assert_contains("ability of Apache Tika", &content);
    assert_contains("extract content", &content);
    assert_contains("an XHTML document", &content);
}

// Java: HtmlParserTest#testParseEmpty
#[test]
fn test_parse_empty() {
    assert_eq!("", body_text(b"", &mut Metadata::new()));
}

// Java: HtmlParserTest#testCharactersDirectlyUnderBodyElement
#[test]
fn test_characters_directly_under_body_element() {
    let content = parse_bytes_to_string(b"<html><body>test</body></html>");
    assert_eq!("test", content);
}

fn assert_relative_link(url: &str, base: &str, relative: &str) {
    let test = format!(
        "<html><head><base href=\"{base}\"></head><body><a href=\"{relative}\">test</a></body></html>"
    );
    let starts = Starts::default();
    let seen = Arc::clone(&starts.0);
    let mut handler = starts;
    parse_with(
        test.as_bytes(),
        &mut handler,
        &mut Metadata::new(),
        &mut ParseContext::new(),
    );
    let links: Vec<String> = seen
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, q, a)| q == "a" && a.get_value_ns("", "href").is_some())
        .map(|(_, _, a)| a.get_value_ns("", "href").unwrap().to_string())
        .collect();
    assert_eq!(1, links.len());
    assert_eq!(url, links[0]);
}

// Java: HtmlParserTest#testBaseHref
#[test]
fn test_base_href() {
    assert_relative_link(
        "http://lucene.apache.org/tika/",
        "http://lucene.apache.org/",
        "tika/",
    );
    assert_relative_link("http://domain.com/?pid=1", "http://domain.com", "?pid=1");
    assert_relative_link(
        "http://domain.com/?pid=2",
        "http://domain.com?pid=1",
        "?pid=2",
    );
    assert_relative_link(
        "http://domain.com/file.html",
        "http://domain.com/path/",
        "/file.html",
    );
    assert_relative_link(
        "http://domain.com/path/file.html",
        "http://domain.com/path/",
        "./file.html",
    );
    assert_relative_link(
        "http://domain.com/path/file.html",
        "http://domain.com/path/",
        "file.html",
    );
    assert_relative_link(
        "http://domain2.com/newpath",
        "http://domain.com/path/to/file",
        "http://domain2.com/newpath",
    );
    assert_relative_link(
        "http://domain.com/path/?pid=1",
        "http://domain.com/path/",
        "?pid=1",
    );
    assert_relative_link(
        "http://domain.com/file?pid=1",
        "http://domain.com/file",
        "?pid=1",
    );
    assert_relative_link(
        "http://domain.com/path/d;p?pid=1",
        "http://domain.com/path/d;p?q#f",
        "?pid=1",
    );
}

// Java: HtmlParserTest#testWhitespaceBetweenTableCells
#[test]
fn test_whitespace_between_table_cells() {
    let content =
        parse_bytes_to_string(b"<html><body><table><tr><td>a</td><td>b</td></table></body></html>");
    assert_contains("a", &content);
    assert_contains("b", &content);
    assert!(!content.contains("ab"));
}

// Java: HtmlParserTest#testHttpEquivCharset
#[test]
fn test_http_equiv_charset() {
    let test = "<html><head><meta http-equiv=\"content-type\" content=\"text/html; charset=ISO-8859-1\" /><title>the name is \u{e1}ndre</title></head><body></body></html>";
    let mut metadata = Metadata::new();
    body_text(&latin1(test), &mut metadata);
    // WHATWG Encoding Standard maps the iso-8859-1 label to windows-1252.
    assert_eq!(
        Some("windows-1252"),
        metadata.get(&*http_headers::CONTENT_ENCODING)
    );
}

// Java: HtmlParserTest#testHtml5Charset
#[test]
fn test_html5_charset() {
    let test = "<html><head><meta charset=\"ISO-8859-15\" /><title>the name is \u{e1}ndre</title></head><body></body></html>";
    let mut metadata = Metadata::new();
    body_text(&latin1(test), &mut metadata);
    assert_eq!(
        Some("ISO-8859-15"),
        metadata.get(&*http_headers::CONTENT_ENCODING)
    );
}

// Java: HtmlParserTest#testEucKrPromotedToMs949Superset
#[test]
fn test_euc_kr_promoted_to_ms949_superset() {
    // U+AC02 is outside EUC-KR but inside x-windows-949 (MS949 bytes 81 41);
    // U+D55C U+AD6D ("Korea") is a normal EUC-KR pair (C7 D1 B1 B9).
    // (Java encodes with x-windows-949, whose encoder is not ported.)
    let mut bytes =
        b"<html><head><meta charset=\"euc-kr\" /><title>title</title></head><body><p>".to_vec();
    bytes.extend([0x81, 0x41, b' ', 0xC7, 0xD1, 0xB1, 0xB9]);
    bytes.extend(b"</p></body></html>");
    let mut metadata = Metadata::new();
    let content = body_text(&bytes, &mut metadata);
    // Metadata reports the *detected* charset ...
    assert_eq!(
        Some("EUC-KR"),
        metadata.get(&*http_headers::CONTENT_ENCODING)
    );
    // ... but decoding used the superset, recorded in DECODED_CHARSET.
    assert_eq!(
        Some(Charset::for_name("x-windows-949").unwrap().name()),
        metadata.get(&*tcp::DECODED_CHARSET)
    );
    assert_contains("\u{AC02}", &content);
    assert!(!content.contains('\u{FFFD}'));
}

// Java: HtmlParserTest#testBig5DecodedWithWhatwgPatch
#[test]
fn test_big5_decoded_with_whatwg_patch() {
    let mut html =
        b"<html><head><meta charset=\"big5\" /><title>t</title></head><body><p>".to_vec();
    html.extend([0xA3, 0xE1, 0xA4, 0xA4]);
    html.extend(b"</p></body></html>");
    let mut metadata = Metadata::new();
    let content = body_text(&html, &mut metadata);
    assert_eq!(Some("Big5"), metadata.get(&*http_headers::CONTENT_ENCODING));
    assert_eq!(
        Some("x-Big5-HKSCS-WHATWG"),
        metadata.get(&*tcp::DECODED_CHARSET)
    );
    assert_contains("\u{20AC}\u{4E2D}", &content);
}

// Java: HtmlParserTest#testDetectOfCharset
#[test]
#[ignore = "Java: @Disabled, thin-signal Latin/CJK: junk reads the lone \u{17d} (C5 BD) as Korean"]
fn test_detect_of_charset() {
    let test = "<html><head><title>\u{17d}</title></head><body></body></html>";
    let mut metadata = Metadata::new();
    body_text(test.as_bytes(), &mut metadata);
    assert_eq!(Some("\u{17d}"), metadata.get(&*tcp::TITLE));
}

// Java: HtmlParserTest#testCdataInHtmlContent
#[test]
fn test_cdata_in_html_content() {
    let test = "<flashTemplate><desc><![CDATA[Spread & bold template]]></desc><path><![CDATA[TmplData\\tmpl.html]]></path><name>plain</name><!-- a real comment --></flashTemplate>";
    let content = body_text(test.as_bytes(), &mut Metadata::new());
    assert!(content.contains("Spread & bold template"), "{content}");
    assert!(content.contains("TmplData\\tmpl.html"), "{content}");
    assert!(content.contains("plain"), "{content}");
    assert!(!content.contains("a real comment"), "{content}");
    assert!(!content.contains("CDATA"), "{content}");
}

// Java: HtmlParserTest#testUsingCharsetInContentTypeHeader
#[test]
fn test_using_charset_in_content_type_header() {
    let test = "<html><head><title>the name is \u{e1}ndre</title></head><body></body></html>";
    let mut metadata = Metadata::new();
    body_text(test.as_bytes(), &mut metadata);
    assert_eq!(
        Some("UTF-8"),
        metadata.get(&*http_headers::CONTENT_ENCODING)
    );
    let mut metadata = Metadata::new();
    metadata.set(&http_headers::CONTENT_TYPE, "text/html; charset=ISO-8859-1");
    body_text(&latin1(test), &mut metadata);
    assert_eq!(
        Some("windows-1252"),
        metadata.get(&*http_headers::CONTENT_ENCODING)
    );
}

// Java: HtmlParserTest#testLineBreak
#[test]
fn test_line_break() {
    let text = parse_bytes_to_string(b"<html><body><div>foo<br>bar</div>baz</body></html>");
    let parts: Vec<&str> = text.split_whitespace().collect();
    assert_eq!(vec!["foo", "bar", "baz"], parts);
}

// Java: HtmlParserTest#testIgnoreCharsetDetectorLanguage
#[test]
fn test_ignore_charset_detector_language() {
    let test = "<html><title>Simple Content</title><body></body></html>";
    let mut metadata = Metadata::new();
    metadata.add(&http_headers::CONTENT_LANGUAGE, "en");
    body_text(test.as_bytes(), &mut metadata);
    assert_eq!(Some("en"), metadata.get(&*http_headers::CONTENT_LANGUAGE));
}

// Java: HtmlParserTest#testHttpEquivCharsetFunkyAttributes
#[test]
fn test_http_equiv_charset_funky_attributes() {
    let test1 = "<html><head><meta http-equiv=\"content-type\" content=\"text/html; charset=ISO-8859-15; charset=iso-8859-15\" /><title>the name is \u{e1}ndre</title></head><body></body></html>";
    let mut metadata = Metadata::new();
    body_text(&latin1(test1), &mut metadata);
    assert_eq!(
        Some("ISO-8859-15"),
        metadata.get(&*http_headers::CONTENT_ENCODING)
    );
    // Some HTML pages have errors like ';;' versus '; ' as separator
    let test2 = "<html><head><meta http-equiv=\"content-type\" content=\"text/html;;charset=ISO-8859-15\" /><title>the name is \u{e1}ndre</title></head><body></body></html>";
    let mut metadata = Metadata::new();
    body_text(&latin1(test2), &mut metadata);
    assert_eq!(
        Some("ISO-8859-15"),
        metadata.get(&*http_headers::CONTENT_ENCODING)
    );
}

// Java: HtmlParserTest#testUsingFunkyCharsetInContentTypeHeader
#[test]
fn test_using_funky_charset_in_content_type_header() {
    let test = "<html><head><title>the name is \u{e1}ndre</title></head><body></body></html>";
    let mut metadata = Metadata::new();
    body_text(test.as_bytes(), &mut metadata);
    assert_eq!(
        Some("UTF-8"),
        metadata.get(&*http_headers::CONTENT_ENCODING)
    );
    let mut metadata = Metadata::new();
    metadata.set(&http_headers::CONTENT_TYPE, "charset=ISO-8859-1;text/html");
    body_text(&latin1(test), &mut metadata);
    assert_eq!(
        Some("windows-1252"),
        metadata.get(&*http_headers::CONTENT_ENCODING)
    );
}

// Java: HtmlParserTest#testMetaHttpEquivWithLotsOfPreambleText
#[test]
fn test_meta_http_equiv_with_lots_of_preamble_text() {
    let mut metadata = Metadata::new();
    jsoup_parser()
        .parse(
            &mut document_stream("big-preamble.html"),
            &mut BodyContentHandler::default(),
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap();
    assert_eq!(
        Some("windows-1251"),
        metadata.get(&*http_headers::CONTENT_ENCODING)
    );
}

// Java: HtmlParserTest#testElementOrdering
#[test]
fn test_element_ordering() {
    let result = transform_html(
        "<html><head><title>Title</title><meta http-equiv=\"content-type\" content=\"text/html\"><link rel=\"next\" href=\"next.html\" /></head><body><p>Simple Content</p></body></html>",
    );
    // Title element in <head> section
    assert!(
        matches(
            "(?s)<html.*<head>.*<title>Title</title>.*</head>.*",
            &result
        ),
        "{result}"
    );
    // No meta elements in body
    assert!(!matches("(?s).*<body>.*<meta. *</body>.*", &result));
    // meta elements should show up in <head> section
    assert!(matches("(?s)<html.*<head>.*<meta .*</head>.*", &result));
    // No link elements in body
    assert!(!matches("(?s).*<body>.*<link .*</body>.*", &result));
    // link element should be in <head> section
    assert!(matches("(?s)<html.*<head>.*<link .*</head>.*", &result));
    // There should be ending elements.
    assert!(matches("(?s).*</body>.*</html>", &result));
}

// Java: HtmlParserTest#testImgUrlExtraction
#[test]
fn test_img_url_extraction() {
    let result = transform_html(
        "<html><head><title>Title</title><base href=\"http://domain.com\" /></head><body><img src=\"image.jpg\" /></body></html>",
    );
    // <img> tag should exist, with fully resolved URL
    assert!(
        matches("(?s).*src=\"http://domain.com/image.jpg\".*", &result),
        "{result}"
    );
}

// Java: HtmlParserTest#testFrameSrcExtraction
#[test]
fn test_frame_src_extraction() {
    let result = transform_html(
        "<html><head><title>Title</title><base href=\"http://domain.com\" /></head><frameset><frame src=\"frame.html\" /></frameset></html>",
    );
    // <frame> tag should exist, with fully resolved URL
    assert!(
        matches(
            "(?s).*<frame .*src=\"http://domain.com/frame.html\"/>.*",
            &result
        ),
        "{result}"
    );
}

// Java: HtmlParserTest#testIFrameSrcExtraction
#[test]
fn test_iframe_src_extraction() {
    let result = transform_html(
        "<html><head><title>Title</title><base href=\"http://domain.com\" /></head><body><iframe src =\"framed.html\" width=\"100%\" height=\"300\"><p>Your browser doesn't support iframes!</p></body></html>",
    );
    // <iframe> tag should exist, with fully resolved URL
    assert!(
        matches(
            "(?s).*<iframe .*src=\"http://domain.com/framed.html\".*",
            &result
        ),
        "{result}"
    );
}

// Java: HtmlParserTest#testAreaExtraction
#[test]
fn test_area_extraction() {
    let result = transform_html(
        "<html><head><title>Title</title><base href=\"http://domain.com\" /></head><body><p><map name=\"map\" id=\"map\"><area shape=\"rect\" href=\"map.html\" alt=\"\" /></map></p></body></html>",
    );
    // <map> tag should exist, with <area> tag with fully resolved URL
    assert!(
        matches(
            "(?s).*<map .*<area .* href=\"http://domain.com/map.html\".*</map>.*",
            &result
        ),
        "{result}"
    );
}

// Java: HtmlParserTest#testObjectExtraction
#[test]
fn test_object_extraction() {
    let result = transform_html(
        "<html><head><title>Title</title><base href=\"http://domain.com\" /></head><body><p><object data=\"object.data\" type=\"text/html\"><param name=\"name\" value=\"value\" /></object></p></body></html>",
    );
    // <object> tag should exist with fully resolved URLs
    assert!(
        matches(
            "(?s).*<object data=\"http://domain.com/object.data\".*<param .*name=\"name\" value=\"value\"/>.*</object>.*",
            &result
        ),
        "<object> tag not correctly found in:\n{result}"
    );
}

// Java: HtmlParserTest#testMetaTagHandling
#[test]
fn test_meta_tag_handling() {
    let mut metadata = Metadata::new();
    metadata.add_str("Content-Type", "text/html; charset=utf-8");
    metadata.add_str("Language", None);
    let result = transform(
        b"<html><body><h1>header</h1><p>some text</p></body></html>",
        &mut metadata,
        &mut ParseContext::new(),
    );
    // <meta> tag for Content-Type should exist, but nothing for Language
    assert!(
        matches(
            "(?s).*<meta name=\"Content-Type\" content=\"text/html; charset=UTF-8\"/>.*",
            &result
        ),
        "{result}"
    );
    assert!(!matches("(?s).*<meta name=\"Language\".*", &result));
}

// Java: HtmlParserTest#testBrokenFrameset
#[test]
#[ignore = "Java: @Disabled, JSoup's dom has an empty body for these structures"]
fn test_broken_frameset() {
    let result = transform_html(
        "<html><head><title>Title</title><base href=\"http://domain.com\" /></head><body><frameset><frame src=\"frame.html\" /></frameset></body></html>",
    );
    // <frame> tag should exist, with fully resolved URL
    assert!(matches(
        "(?s).*<frame .* src=\"http://domain.com/frame.html\"/>.*",
        &result
    ));
    // <body> tag should not exist.
    assert!(!matches("(?s).*<body>.*", &result));
    // Test the example from the Nutch project.
    let result = transform_html(
        "<html><head><title> my title </title></head><body><frameset rows=\"20,*\"><frame src=\"top.html\"></frame><frameset cols=\"20,*\"><frame src=\"left.html\"></frame><frame src=\"invalid.html\"/></frame><frame src=\"right.html\"></frame></frameset></frameset></body></html>",
    );
    // <frame> tags should exist, with relative URL (no base element specified)
    for src in ["top.html", "left.html", "invalid.html", "right.html"] {
        assert!(matches(
            &format!("(?s).*<frame .* src=\"{src}\"/>.*"),
            &result
        ));
    }
    // <body> tag should not exist.
    assert!(!matches("(?s).*<body>.*", &result));
}

// Java: HtmlParserTest#testBoilerplateDelegation
#[test]
fn test_boilerplate_delegation() {
    let bytes = std::fs::read(test_document("boilerplate.html")).unwrap();
    let content = transform(&bytes, &mut Metadata::new(), &mut ParseContext::new());
    // Should have <html>, <head>, <title>, <body> elements
    assert!(
        matches(
            "(?s).*<html xmlns=\"http://www.w3.org/1999/xhtml\" lang=\"en\">.*</html>.*",
            &content
        ),
        "{content}"
    );
    assert!(matches("(?s).*<head>.*</head>.*", &content));
    assert!(matches("(?s).*<title>Title</title>.*", &content));
    assert!(matches("(?s).*<body>.*</body>.*", &content));
}

// Java: HtmlParserTest#testLinkHrefResolution
#[test]
fn test_link_href_resolution() {
    let result = transform_html(
        "<html><head><title>Title</title><base href=\"http://domain.com\" /><link rel=\"next\" href=\"next.html\" /></head><body></body></html>",
    );
    // <link> tag should exist in <head>, with fully resolved URL
    assert!(
        matches(
            "(?s).*<head>.*<link rel=\"next\" href=\"http://domain.com/next.html\"/>.*</head>.*",
            &result
        ),
        "{result}"
    );
}

// Java: HtmlParserTest#testPushback
#[test]
fn test_pushback() {
    // Java asserts the content is not null
    parse_to_string(&mut document_stream("tika434.html"), &mut Metadata::new());
}

// Java: HtmlParserTest#testIdentityMapper
#[test]
fn test_identity_mapper() {
    let mut context = ParseContext::new();
    context.set::<Arc<dyn HtmlMapper>>(Some(Arc::new(IdentityHtmlMapper::INSTANCE)));
    let result = transform(
        b"<html><head><title>Title</title></head><body></body></html>",
        &mut Metadata::new(),
        &mut context,
    );
    // Make sure we don't get <body><BODY/></body>
    assert!(matches("(?s).*<body/>.*", &result), "{result}");
}

// Java: HtmlParserTest#testNewlineAndIndent
#[test]
fn test_newline_and_indent() {
    let result = body_text(
        b"<html><head><title>Title</title></head><body><ul><li>one</li></ul></body></html>",
        &mut Metadata::new(),
    );
    // Make sure we get <tab>, "one", newline, newline
    assert!(matches("\tone\n\n", &result), "{result:?}");
}

// Java: HtmlParserTest#testHtmlLanguage
#[test]
fn test_html_language() {
    let mut metadata = Metadata::new();
    let result = transform(
        b"<html lang=\"fr\"></html>",
        &mut metadata,
        &mut ParseContext::new(),
    );
    assert_eq!(Some("fr"), metadata.get(&*http_headers::CONTENT_LANGUAGE));
    assert!(
        matches("(?s)<html[^>]* lang=\"fr\".*", &result),
        "Missing HTML lang attribute: {result}"
    );
}

// Java: HtmlParserTest#testOpenGraphMetadata
#[test]
fn test_open_graph_metadata() {
    let test1 = "<html><head><meta property=\"og:description\" content=\"some description\" /><meta property=\"og:image\" content=\"http://example.com/image1.jpg\" /><meta property=\"og:image\" content=\"http://example.com/image2.jpg\" /><title>hello</title></head><body></body></html>";
    let mut metadata = Metadata::new();
    body_text(&latin1(test1), &mut metadata);
    assert_eq!(
        Some("some description"),
        metadata.get(&format!("{}og:description", html::PREFIX_HTML_META))
    );
    assert!(metadata.is_multi_valued(&format!("{}og:image", html::PREFIX_HTML_META)));
}

// Java: HtmlParserTest#testUserDefinedCharset
#[test]
fn test_user_defined_charset() {
    // TIKA-1011; Java asserts the content is not null
    parse_to_string(
        &mut document_stream("testUserDefinedCharset.mhtml"),
        &mut Metadata::new(),
    );
}

// Java: HtmlParserTest#testNoisyMetaCharsetHeaders
#[test]
fn test_noisy_meta_charset_headers() {
    // TIKA-1001
    let hit = "\u{0623}\u{0639}\u{0631}\u{0628}";
    for i in 1..=4 {
        let file_name = format!("testHTMLNoisyMetaEncoding_{i}.html");
        let content = parse_to_string(&mut document_stream(&file_name), &mut Metadata::new());
        assert!(content.contains(hit), "testing: {file_name}");
    }
}

// Java: HtmlParserTest#testLocator
#[test]
#[ignore = "Java: @Disabled, jsoup doesn't seem to deal with locators"]
fn test_locator() {
    // the text's line and column through the document locator: neither
    // jsoup nor this port sets one
    let mut handler = Starts::default();
    jsoup_parser()
        .parse(
            &mut document_stream("testHTML.html"),
            &mut handler,
            &mut Metadata::new(),
            &mut ParseContext::new(),
        )
        .unwrap();
    panic!("no locator");
}

// Java: HtmlParserTest#testFirstTitleValueisSetToMetadata
#[test]
fn test_first_title_valueis_set_to_metadata() {
    let test = "<html><title>Simple Content</title><body><h1></h1><title>TitleToIgnore</title></body></html>";
    let mut metadata = Metadata::new();
    body_text(test.as_bytes(), &mut metadata);
    // Expecting first title to be set in meta data and second one to be
    // ignored.
    assert_eq!(Some("Simple Content"), metadata.get(&*tcp::TITLE));
}

// Java: HtmlParserTest#testMisleadingMetaContentTypeTags
#[test]
fn test_misleading_meta_content_type_tags() {
    // TIKA-1519
    let test = "<html><head><meta http-equiv=\"content-type\" content=\"text/html; charset=UTF-ELEVEN\"></head><title>title</title><body>body</body></html>";
    let mut metadata = Metadata::new();
    body_text(test.as_bytes(), &mut metadata);
    assert_eq!(
        Some("text/html; charset=UTF-ELEVEN"),
        metadata.get(&*tcp::CONTENT_TYPE_HINT)
    );
    assert_eq!(
        Some("text/html; charset=windows-1252"),
        metadata.get(&*http_headers::CONTENT_TYPE)
    );
    let test = "<html><head><meta http-equiv=\"content-type\" content=\"application/pdf\"></head><title>title</title><body>body</body></html>";
    let mut metadata = Metadata::new();
    body_text(test.as_bytes(), &mut metadata);
    assert_eq!(
        Some("application/pdf"),
        metadata.get(&*tcp::CONTENT_TYPE_HINT)
    );
    assert_eq!(
        Some("text/html; charset=windows-1252"),
        metadata.get(&*http_headers::CONTENT_TYPE)
    );
    // test two content values
    let test = "<html><head><meta http-equiv=\"content-type\" content=\"application/pdf\" content=\"application/ms-word\"></head><title>title</title><body>body</body></html>";
    let mut metadata = Metadata::new();
    body_text(test.as_bytes(), &mut metadata);
    assert_eq!(
        Some("application/pdf"),
        metadata.get(&*tcp::CONTENT_TYPE_HINT)
    );
    assert_eq!(
        Some("text/html; charset=windows-1252"),
        metadata.get(&*http_headers::CONTENT_TYPE)
    );
}

/// `AUTO_DETECT_PARSER.parse(bytes, new BodyContentHandler(), metadata)`.
fn auto_detect(bytes: &[u8], metadata: &mut Metadata) {
    default_auto_detect_parser()
        .parse(
            &mut TikaInputStream::from_bytes(bytes.to_vec()),
            &mut BodyContentHandler::default(),
            metadata,
            &mut ParseContext::new(),
        )
        .unwrap();
}

// Java: HtmlParserTest#testXHTMLWithMisleading
#[test]
fn test_xhtml_with_misleading() {
    // first test an acceptable XHTML header with http-equiv tags
    let test = "<?xml version=\"1.0\" ?><!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Transitional//EN\" \"http://www.w3.org/TR/xhtml1/DTD/xhtml1-transitional.dtd\">\n<html xmlns=\"http://www.w3.org/1999/xhtml\">\n<head>\n<meta http-equiv=\"Content-Type\" content=\"text/html; charset=iso-8859-1\" />\n<title>title</title></head><body>body</body></html>";
    let mut metadata = Metadata::new();
    auto_detect(test.as_bytes(), &mut metadata);
    assert_eq!(
        Some("text/html; charset=iso-8859-1"),
        metadata.get(&*tcp::CONTENT_TYPE_HINT)
    );
    // WHATWG Encoding Standard maps the iso-8859-1 label to windows-1252.
    assert_eq!(
        Some("application/xhtml+xml; charset=windows-1252"),
        metadata.get(&*http_headers::CONTENT_TYPE)
    );
    let test = "<?xml version=\"1.0\" ?><!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Transitional//EN\" \"http://www.w3.org/TR/xhtml1/DTD/xhtml1-transitional.dtd\">\n<html xmlns=\"http://www.w3.org/1999/xhtml\">\n<head>\n<meta http-equiv=\"Content-Type\" content=\"text/html; charset=iso-NUMBER_SEVEN\" />\n<title>title</title></head><body>body</body></html>";
    let mut metadata = Metadata::new();
    auto_detect(test.as_bytes(), &mut metadata);
    assert_eq!(
        Some("text/html; charset=iso-NUMBER_SEVEN"),
        metadata.get(&*tcp::CONTENT_TYPE_HINT)
    );
    assert_eq!(
        Some("application/xhtml+xml; charset=windows-1252"),
        metadata.get(&*http_headers::CONTENT_TYPE)
    );
}

fn assert_script_link(html: &str, url: &str) {
    // IdentityHtmlMapper is needed to extract <script> tags
    let mut context = ParseContext::new();
    context.set::<Arc<dyn HtmlMapper>>(Some(Arc::new(IdentityHtmlMapper::INSTANCE)));
    let mut metadata = Metadata::new();
    metadata.set(&http_headers::CONTENT_TYPE, "text/html");
    let mut handler = Starts::default();
    let seen = Arc::clone(&handler.0);
    parse_with(html.as_bytes(), &mut handler, &mut metadata, &mut context);
    let links: Vec<String> = seen
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, q, a)| q == "script" && a.get_value_ns("", "src").is_some())
        .map(|(_, _, a)| a.get_value_ns("", "src").unwrap().to_string())
        .collect();
    assert_eq!(1, links.len());
    assert_eq!(url, links[0]);
}

// Java: HtmlParserTest#testScriptSrc
#[test]
fn test_script_src() {
    let url = "http://domain.com/logic.js";
    assert_script_link(
        &format!("<html><body><script src=\"{url}\"></script></body></html>"),
        url,
    );
    assert_script_link(
        &format!("<html><head><script src=\"{url}\"></script></head></html>"),
        url,
    );
}

// Java: HtmlParserTest#testAllHeadElements
#[test]
fn test_all_head_elements() {
    // TIKA-1980; IdentityHtmlMapper is needed to extract <script> tags
    let mut context = ParseContext::new();
    context.set::<Arc<dyn HtmlMapper>>(Some(Arc::new(IdentityHtmlMapper::INSTANCE)));
    let mut metadata = Metadata::new();
    metadata.set(&http_headers::CONTENT_TYPE, "text/html");
    let mut handler = Starts::default();
    let seen = Arc::clone(&handler.0);
    jsoup_parser()
        .parse(
            &mut document_stream("testHTML_head.html"),
            &mut handler,
            &mut metadata,
            &mut context,
        )
        .unwrap();
    let mut tag_frequencies: HashMap<String, i32> = HashMap::new();
    for (_, q, _) in seen.lock().unwrap().iter() {
        *tag_frequencies.entry(q.clone()).or_default() += 1;
    }
    assert_eq!(1, tag_frequencies["title"]);
    assert_eq!(12, tag_frequencies["meta"]);
    assert_eq!(12, tag_frequencies["link"]);
    assert_eq!(6, tag_frequencies["script"]);
}

// Java: HtmlParserTest#testSkippingCommentsInEncodingDetection
#[test]
fn test_skipping_comments_in_encoding_detection() {
    let bytes = format!(
        "<html><head><!--<meta http-equiv=\"Content-Type\" content=\"text/html; charset=ISO-8859-1\"> -->\n   <meta http-equiv=\"Content-Type\" content=\"text/html; charset=utf-8\" /></head>{}<body>有什么需要我帮你的</body></html>",
        " ".repeat(10000)
    );
    let r = get_xml_bytes(
        bytes.as_bytes(),
        default_auto_detect_parser().as_ref(),
        Metadata::new(),
    );
    assert_contains("有什么需要我帮你的", &r.xml);
}

// Java: HtmlParserTest#testBadScript
#[test]
#[ignore = "Java: @Disabled until TIKA-1896 is fixed"]
fn test_bad_script() {
    let xml = get_xml_file("testHTMLBadScript.html").xml;
    assert_contains("This is a test", &xml);
    assert_not_contained("cool", &xml);
}

// Java: HtmlParserTest#testGoodScript
#[test]
fn test_good_script() {
    let xml = get_xml_file("testHTMLGoodScript.html").xml;
    assert_contains("This is a test", &xml);
    assert_not_contained("cool", &xml);
}

// Java: HtmlParserTest#testScriptInBody
#[test]
fn test_script_in_body() {
    let xml = get_xml_file("testHTML_script_in_body.html").xml;
    assert_contains("This is a test", &xml);
    assert_not_contained("cool", &xml);
}

// Java: HtmlParserTest#testExtractScript
#[test]
fn test_extract_script() {
    let mut p = jsoup_parser();
    p.set_extract_scripts(true);
    // TIKA-2550 -- make absolutely sure that macros are still extracted with
    // the ToTextHandler
    let metadata_list =
        get_recursive_metadata_with("testHTMLGoodScript.html", Arc::new(p), HandlerType::Text);
    assert_eq!(2, metadata_list.len());
    assert_eq!(
        Some("MACRO"),
        metadata_list[1].get(&*tcp::EMBEDDED_RESOURCE_TYPE)
    );
    assert_contains("cool", metadata_list[1].get(&*tcp::TIKA_CONTENT).unwrap());
    assert_not_contained("cool", metadata_list[0].get(&*tcp::TIKA_CONTENT).unwrap());
}

/// `tika-config-html-extract-scripts.json` loaded: the default parsers,
/// the `jsoup-parser` configured with `extractScripts`.
fn extract_scripts_auto_detect_parser() -> Arc<dyn Parser> {
    let mut parsers: Vec<Arc<dyn Parser>> =
        vec![Arc::new(JSoupParser::with_config(JSoupParserConfig {
            extract_scripts: true,
        }))];
    parsers.extend(tika_parser_text::parsers());
    auto_detect_parser(parsers)
}

// Java: HtmlParserTest#testConfigExtractScript
#[test]
fn test_config_extract_script() {
    let metadata_list = get_recursive_metadata_with(
        "testHTMLGoodScript.html",
        extract_scripts_auto_detect_parser(),
        HandlerType::Xml,
    );
    assert_eq!(2, metadata_list.len());
    assert_eq!(
        Some("MACRO"),
        metadata_list[1].get(&*tcp::EMBEDDED_RESOURCE_TYPE)
    );
    assert_contains("cool", metadata_list[1].get(&*tcp::TIKA_CONTENT).unwrap());
    assert_not_contained("cool", metadata_list[0].get(&*tcp::TIKA_CONTENT).unwrap());
}

/// `getEncoding(detector, path)`: the first result's charset, or `NULL`.
fn get_encoding(detector: &dyn tika_core::detect::EncodingDetector, p: &std::path::Path) -> String {
    let mut tis = TikaInputStream::from_path(p).unwrap();
    let results = detector
        .detect(
            Some(&mut tis),
            &mut Metadata::new(),
            &mut ParseContext::new(),
        )
        .unwrap();
    results.first().map_or_else(
        || "NULL".to_string(),
        |r| r.get_charset().name().to_string(),
    )
}

// Java: HtmlParserTest#testMultiThreadingEncodingDetection
#[test]
fn test_multi_threading_encoding_detection() {
    let mut detectors = tika_encoding_detector_html::encoding_detectors();
    detectors.extend(tika_encoding_detector_mojibuster::encoding_detectors());
    detectors.extend(tika_ml_junkdetect::encoding_detectors());
    detectors.extend(tika_core::detect::tika_core_encoding_detectors());
    let dir = test_document("");
    let paths: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            let n = p.to_string_lossy();
            n.ends_with(".txt") || n.ends_with(".html")
        })
        .collect();
    for detector in detectors {
        let encodings: HashMap<_, _> = paths
            .iter()
            .map(|p| (p.clone(), get_encoding(detector.as_ref(), p)))
            .collect();
        let queue = Arc::new(Mutex::new(paths.clone()));
        std::thread::scope(|s| {
            for _ in 0..=paths.len() {
                let (queue, encodings, detector) = (Arc::clone(&queue), &encodings, &detector);
                s.spawn(move || {
                    loop {
                        let Some(p) = queue.lock().unwrap().pop() else {
                            return;
                        };
                        assert_eq!(
                            encodings[&p],
                            get_encoding(detector.as_ref(), &p),
                            "detector class={} : file={}",
                            detector.class_name(),
                            p.display()
                        );
                    }
                });
            }
        });
    }
}

// Java: HtmlParserTest#testCharsetsNotSupportedByIANA
#[test]
fn test_charsets_not_supported_by_iana() {
    assert_contains(
        "This is a sample text",
        &get_xml_file("testHTML_charset_utf8.html").xml,
    );
    assert_contains(
        "This is a sample text",
        &get_xml_file("testHTML_charset_utf16le.html").xml,
    );
}

// Java: HtmlParserTest#testSkippingDataURIInScriptNode
#[test]
fn test_skipping_data_uri_in_script_node() {
    // TIKA-2759 skip data: uri element if inside a script; default behavior
    let metadata_list = get_recursive_metadata("testHTML_embedded_data_uri_js.html");
    assert_eq!(1, metadata_list.len());
    assert_not_contained(
        "alert( 'Hello, world!' );",
        metadata_list[0].get(&*tcp::TIKA_CONTENT).unwrap(),
    );
    // make sure to include it if a user wants scripts to be extracted
    let metadata_list = get_recursive_metadata_with(
        "testHTML_embedded_data_uri_js.html",
        extract_scripts_auto_detect_parser(),
        HandlerType::Xml,
    );
    assert_eq!(2, metadata_list.len());
    assert_contains(
        "alert( 'Hello, world!' );",
        metadata_list[1].get(&*tcp::TIKA_CONTENT).unwrap(),
    );
}

// Java: HtmlParserTest#testMetadataMapping
#[test]
fn test_metadata_mapping() {
    let metadata_list = get_recursive_metadata("testHTML_metadata.html");
    let m = &metadata_list[0];
    assert_eq!(Some("Free Web tutorials"), m.get(&*tcp::DESCRIPTION));
    assert_eq!(Some("HTML,CSS,XML,JavaScript"), m.get(&*tcp::SUBJECT));
    assert_eq!(Some("HTML,CSS,XML,JavaScript"), m.get(&*office::KEYWORDS));
    assert_eq!(Some("OldMetaTitle"), m.get(&*tcp::TITLE));
    assert_eq!(Some("John Doe"), m.get(&*tcp::CREATOR));
}

// Java: HtmlParserTest#testPreferenceForTitleElement
#[test]
fn test_preference_for_title_element() {
    // the <title> element is preferred over the title attribute
    let metadata_list = get_recursive_metadata("testHTML_metadata_two_titles.html");
    let m = &metadata_list[0];
    assert_eq!(Some("ActualTitle"), m.get(&*tcp::TITLE));
    assert_eq!(
        Some("OldMetaTitle"),
        m.get(&format!("{}{}", html::PREFIX_HTML_META, tcp::TITLE.name()))
    );
}

// Java: HtmlParserTest#testStreamNotClosed
#[test]
fn test_stream_not_closed() {
    let bytes = std::fs::read(test_document("testHTML.html")).unwrap();
    let mut tis = TikaInputStream::from_stream(ByteArrayInputStream::new(bytes), None, None);
    // spool tika stream to disk
    let tmp = tis.get_path().unwrap();
    jsoup_parser()
        .parse(
            &mut tis,
            &mut WriteOutContentHandler::default(),
            &mut Metadata::new(),
            &mut ParseContext::new(),
        )
        .unwrap();
    // make sure that the tmp file is still there
    assert!(tmp.is_file());
}

// Java: HtmlParserTest#testJsoupKnownSelfCloseableTags
#[test]
fn test_jsoup_known_self_closeable_tags() {
    // https://github.com/jhy/jsoup/issues/2329
    let html = "<html><head><script src=\"blah\"/></head><body>this is content</body></html";
    let xml = get_xml_bytes(
        html.as_bytes(),
        default_auto_detect_parser().as_ref(),
        Metadata::new(),
    )
    .xml;
    assert_contains("this is content", &xml);
}

// Java: HtmlParserTest#testSupSubKept
#[test]
fn test_sup_sub_kept() {
    let html = "<html><body><p>E = mc<SUP>2</SUP> and H<sub>2</sub>O</p></body></html>";
    let xml = get_xml_bytes(
        html.as_bytes(),
        default_auto_detect_parser().as_ref(),
        Metadata::new(),
    )
    .xml;
    assert_contains("E = mc<sup>2</sup> and H<sub>2</sub>O", &xml);
}

// Java: HtmlParserTest#testRejectedUtf8Bom
#[test]
fn test_rejected_utf8_bom() {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend(encode(
        "<html><head><meta charset=\"windows-1252\"></head><body><p>Caf\u{e9} au lait, cr\u{e8}me br\u{fb}l\u{e9}e et g\u{e2}teau \u{e0} la fran\u{e7}aise.</p></body></html>",
        "windows-1252",
    ));
    let r = get_xml_bytes(
        &bytes,
        default_auto_detect_parser().as_ref(),
        Metadata::new(),
    );
    assert_eq!(
        Some("windows-1252"),
        r.metadata.get(&*http_headers::CONTENT_ENCODING)
    );
    assert_contains("<p>Caf\u{e9} au lait, cr\u{e8}me br\u{fb}l\u{e9}e", &r.xml);
    assert_not_contained("\u{ef}\u{bb}\u{bf}", &r.xml);
    assert_not_contained("\u{feff}", &r.xml);
}
