// SPDX-License-Identifier: Apache-2.0

//! Ports of `XHTMLContentHandlerTest`, `SafeContentHandlerTest` and
//! `BodyContentHandlerTest#testOutputStream`.

mod common;

use std::cell::RefCell;
use std::rc::Rc;

use tika_core::java::io::OutputStreamWriter;
use tika_core::metadata::{Metadata, tika_core_properties};
use tika_core::parser::ParseContext;
use tika_core::sax::{
    Attributes, BodyContentHandler, ContentHandler, SafeContentHandler, SaxOutputConfig, SaxResult,
    ToHtmlContentHandler, ToXmlContentHandler, WriteOutContentHandler, XHTML, XhtmlContentHandler,
};

/// Java `String.split("\\s+")`: a leading empty piece is kept, trailing
/// ones dropped.
fn java_split_ws(s: &str) -> Vec<&str> {
    let mut v: Vec<&str> = s
        .split([' ', '\t', '\n', '\u{0B}', '\u{0C}', '\r'])
        .collect();
    // runs of separators make empty pieces inside; Java's \s+ merges them
    let leading_empty = v.first().is_some_and(|w| w.is_empty());
    v.retain(|w| !w.is_empty());
    if leading_empty && !v.is_empty() {
        v.insert(0, "");
    }
    v
}

/// `getRealWords`: the non-empty words.
fn real_words(s: &str) -> Vec<&str> {
    s.split_whitespace().collect()
}

fn body_text(f: impl FnOnce(&mut XhtmlContentHandler) -> SaxResult) -> String {
    let metadata = Metadata::new();
    let mut output = BodyContentHandler::default();
    {
        let mut xhtml = XhtmlContentHandler::new(&mut output, &metadata);
        f(&mut xhtml).unwrap();
    }
    output.as_string()
}

// Java: XHTMLContentHandlerTest#testExtraWhitespace
#[test]
fn test_extra_whitespace() {
    let out = body_text(|x| {
        x.start_document()?;
        x.element("p", "foo")?;
        x.start_element_named("p")?;
        x.characters_str("b")?;
        x.element("b", "a")?; // inlines should not cause extra whitespace
        x.characters_str("r")?;
        x.end_element_named("p")?;
        x.start_element_named("table")?;
        x.start_element_named("tr")?;
        x.element("th", "x")?;
        x.element("th", "y")?;
        x.end_element_named("tr")?;
        x.start_element_named("tr")?;
        x.element("td", "a")?;
        x.element("td", "b")?;
        x.end_element_named("tr")?;
        x.end_element_named("table")?;
        x.end_document()
    });
    assert_eq!(vec!["foo", "bar", "x", "y", "a", "b"], java_split_ws(&out));
}

// Java: XHTMLContentHandlerTest#testWhitespaceWithOptions
#[test]
fn test_whitespace_with_options() {
    let out = body_text(|x| {
        x.start_document()?;
        x.start_element_named("form")?;
        x.start_element_named("select")?;
        x.element("option", "opt1")?;
        x.element("option", "opt2")?;
        x.end_element_named("select")?;
        x.end_element_named("form")?;
        x.end_document()
    });
    assert_eq!(vec!["opt1", "opt2"], java_split_ws(&out));
}

// Java: XHTMLContentHandlerTest#testWhitespaceWithMenus
#[test]
fn test_whitespace_with_menus() {
    let out = body_text(|x| {
        x.start_document()?;
        x.start_element_named("menu")?;
        x.element("li", "one")?;
        x.element("li", "two")?;
        x.end_element_named("menu")?;
        x.end_document()
    });
    assert_eq!(vec!["one", "two"], real_words(&out));
}

fn item_attributes() -> Attributes {
    let mut attributes = Attributes::new();
    attributes.add_attribute(XHTML, "itemscope", "itemscope", "", "");
    attributes.add_attribute(XHTML, "itemtype", "itemtype", "", "http://schema.org/Event");
    attributes
}

fn html_with_root(element: &str) -> String {
    let metadata = Metadata::new();
    let mut html = ToHtmlContentHandler::new();
    {
        let mut x = XhtmlContentHandler::new(&mut html, &metadata);
        x.start_document().unwrap();
        x.start_element(XHTML, element, element, &item_attributes())
            .unwrap();
        x.end_element_named(element).unwrap();
        x.end_document().unwrap();
    }
    html.as_string()
}

// Java: XHTMLContentHandlerTest#testAttributesOnBody
#[test]
fn test_attributes_on_body() {
    assert!(html_with_root("body").contains("itemscope"));
}

// Java: XHTMLContentHandlerTest#testAttributesOnHtml
#[test]
fn test_attributes_on_html() {
    assert!(html_with_root("html").contains("itemscope"));
}

fn invalid_control(c: char) {
    let value = format!("a{c}z");
    let out = body_text(|x| {
        x.start_document()?;
        x.start_element_named("menu")?;
        x.element("li", value.as_str())?;
        x.end_element_named("menu")?;
        x.end_document()
    });
    assert_eq!(vec!["a\u{FFFD}z"], real_words(&out));
}

// Java: XHTMLContentHandlerTest#testInvalidControlCharacter0x7F
#[test]
fn test_invalid_control_character_0x7f() {
    invalid_control('\u{7F}');
}

// Java: XHTMLContentHandlerTest#testInvalidControlCharacter0x9F
#[test]
fn test_invalid_control_character_0x9f() {
    invalid_control('\u{9F}');
}

// Java: XHTMLContentHandlerTest#testInvalidControlCharacter0x93
#[test]
fn test_invalid_control_character_0x93() {
    invalid_control('\u{93}');
}

fn titled_metadata() -> Metadata {
    let mut metadata = Metadata::new();
    metadata.set(&tika_core_properties::TITLE, "Test Title");
    metadata.set_str("author", "Test Author");
    metadata
}

fn html_with_config(config: Option<SaxOutputConfig>, use_context: bool) -> String {
    let metadata = titled_metadata();
    let mut context = ParseContext::new();
    if let Some(c) = config {
        context.set(Some(c));
    }
    let mut html = ToHtmlContentHandler::new();
    {
        let mut x = if use_context {
            XhtmlContentHandler::with_context(&mut html, &metadata, Some(&context))
        } else {
            XhtmlContentHandler::with_context(&mut html, &metadata, None)
        };
        x.start_document().unwrap();
        x.element("p", "content").unwrap();
        x.end_document().unwrap();
    }
    html.as_string()
}

// Java: XHTMLContentHandlerTest#testDefaultConfigIncludesMetadataAndTitle
#[test]
fn test_default_config_includes_metadata_and_title() {
    let metadata = titled_metadata();
    let mut html = ToHtmlContentHandler::new();
    {
        let mut x = XhtmlContentHandler::new(&mut html, &metadata);
        x.start_document().unwrap();
        x.element("p", "content").unwrap();
        x.end_document().unwrap();
    }
    let result = html.as_string();
    assert!(
        result.contains("<title>Test Title</title>"),
        "Should contain title"
    );
    assert!(
        result.contains("<meta name=\"author\" content=\"Test Author\""),
        "Should contain metadata"
    );
}

// Java: XHTMLContentHandlerTest#testConfigSkipMetadataInHead
#[test]
fn test_config_skip_metadata_in_head() {
    let mut config = SaxOutputConfig::new();
    config.set_write_metadata_to_head(false);
    let result = html_with_config(Some(config), true);
    assert!(
        result.contains("<title>Test Title</title>"),
        "Should still contain title"
    );
    assert!(
        !result.contains("<meta name=\"author\""),
        "Should NOT contain metadata"
    );
}

// Java: XHTMLContentHandlerTest#testConfigSkipTitle
#[test]
fn test_config_skip_title() {
    let mut config = SaxOutputConfig::new();
    config.set_include_title(false);
    let result = html_with_config(Some(config), true);
    assert!(!result.contains("<title>"), "Should NOT contain title");
    assert!(
        result.contains("<meta name=\"author\" content=\"Test Author\""),
        "Should still contain metadata"
    );
}

// Java: XHTMLContentHandlerTest#testConfigSkipBothMetadataAndTitle
#[test]
fn test_config_skip_both_metadata_and_title() {
    let mut config = SaxOutputConfig::new();
    config.set_write_metadata_to_head(false);
    config.set_include_title(false);
    let result = html_with_config(Some(config), true);
    assert!(!result.contains("<title>"), "Should NOT contain title");
    assert!(
        !result.contains("<meta name=\"author\""),
        "Should NOT contain metadata"
    );
    assert!(
        result.contains("<head>") && result.contains("</head>"),
        "Should still have head element"
    );
    assert!(result.contains("content"), "Should have body content");
}

// Java: XHTMLContentHandlerTest#testNullParseContextUsesDefaults
#[test]
fn test_null_parse_context_uses_defaults() {
    let result = html_with_config(None, false);
    assert!(
        result.contains("<title>Test Title</title>"),
        "Should contain title"
    );
    assert!(
        result.contains("<meta name=\"author\" content=\"Test Author\""),
        "Should contain metadata"
    );
}

/// `body(events)`: the trimmed XML between `<body>` and `</body>`.
fn body(f: impl FnOnce(&mut XhtmlContentHandler) -> SaxResult) -> String {
    let metadata = Metadata::new();
    let mut out = ToXmlContentHandler::new();
    {
        let mut x = XhtmlContentHandler::new(&mut out, &metadata);
        x.start_document().unwrap();
        f(&mut x).unwrap();
        x.end_document().unwrap();
    }
    let xml = out.as_string();
    let start = xml.find("<body>").unwrap() + 6;
    let end = xml.find("</body>").unwrap();
    // Java String.strip(): Character.isWhitespace at both ends
    xml[start..end]
        .trim_matches(tika_core::java::java_is_whitespace)
        .to_string()
}

// Java: XHTMLContentHandlerTest#testEmptyAndBlankInlineFormattingDropped
#[test]
fn test_empty_and_blank_inline_formatting_dropped() {
    let b = body(|x| {
        x.start_element_named("p")?;
        x.characters_str("a")?;
        x.start_element_named("b")?;
        x.end_element_named("b")?;
        x.characters_str("b")?;
        x.start_element_named("i")?;
        x.characters_str(" ")?;
        x.end_element_named("i")?;
        x.characters_str("c")?;
        x.start_element_named("sup")?;
        x.start_element_named("sub")?;
        x.characters_str("\u{A0}")?;
        x.end_element_named("sub")?;
        x.end_element_named("sup")?;
        x.characters_str("d")?;
        x.end_element_named("p")
    });
    assert_eq!("<p>ab c\u{A0}d</p>", b);
}

// Java: XHTMLContentHandlerTest#testEdgeWhitespaceMovedOutsideInlineFormatting
#[test]
fn test_edge_whitespace_moved_outside_inline_formatting() {
    let b = body(|x| {
        x.start_element_named("p")?;
        x.characters_str("a")?;
        x.start_element_named("b")?;
        x.characters_str(" Note: ")?;
        x.end_element_named("b")?;
        x.characters_str("b ")?;
        x.start_element_named("b")?;
        x.start_element_named("i")?;
        x.characters_str("x")?;
        x.characters_str(" ")?;
        x.end_element_named("i")?;
        x.characters_str(" y ")?;
        x.end_element_named("b")?;
        x.characters_str("z")?;
        x.end_element_named("p")
    });
    assert_eq!("<p>a <b>Note:</b> b <b><i>x</i>  y</b> z</p>", b);
}

// Java: XHTMLContentHandlerTest#testUnderlineAndStrikeKeepWhitespace
#[test]
fn test_underline_and_strike_keep_whitespace() {
    let b = body(|x| {
        x.start_element_named("p")?;
        x.characters_str("Name:")?;
        x.start_element_named("u")?;
        x.characters_str("   ")?;
        x.end_element_named("u")?;
        x.start_element_named("s")?;
        x.end_element_named("s")?;
        x.end_element_named("p")
    });
    assert_eq!("<p>Name:<u>   </u><s /></p>", b);
}

/// Records start, end and character events as text.
struct Events(Rc<RefCell<Vec<String>>>);

impl ContentHandler for Events {
    fn start_element(&mut self, _u: &str, _l: &str, name: &str, _a: &Attributes) -> SaxResult {
        self.0.borrow_mut().push(format!("<{name}>"));
        Ok(())
    }
    fn end_element(&mut self, _u: &str, _l: &str, name: &str) -> SaxResult {
        self.0.borrow_mut().push(format!("</{name}>"));
        Ok(())
    }
    fn characters(&mut self, ch: &str) -> SaxResult {
        self.0.borrow_mut().push(ch.to_string());
        Ok(())
    }
}

// Java: XHTMLContentHandlerTest#testMismatchedInlineEndIsNotRepaired
#[test]
fn test_mismatched_inline_end_is_not_repaired() {
    let events = Rc::new(RefCell::new(Vec::new()));
    let metadata = Metadata::new();
    let mut x = XhtmlContentHandler::new(Events(Rc::clone(&events)), &metadata);
    x.start_document().unwrap();
    x.start_element_named("p").unwrap();
    x.start_element_named("b").unwrap();
    x.end_element_named("i").unwrap();
    x.characters_str("a").unwrap();
    x.end_element_named("b").unwrap();
    x.end_element_named("p").unwrap();
    x.end_document().unwrap();
    let all = events.borrow().concat();
    assert!(all.contains("<p><b></i>a</b></p>"), "{all}");
}

// Java: XHTMLContentHandlerTest#testInlineFormattingAroundBlockAndBreak
#[test]
fn test_inline_formatting_around_block_and_break() {
    let b = body(|x| {
        x.start_element_named("p")?;
        x.start_element_named("b")?;
        x.characters_str("a ")?;
        x.start_element_named("br")?;
        x.end_element_named("br")?;
        x.characters_str(" b")?;
        x.end_element_named("b")?;
        x.end_element_named("p")
    });
    assert_eq!("<p><b>a <br />\n b</b></p>", b);
}

// Java: BodyContentHandlerTest#testOutputStream
#[test]
fn test_output_stream() {
    let mut buffer = Vec::new();
    {
        let metadata = Metadata::new();
        let mut xhtml = XhtmlContentHandler::new(
            BodyContentHandler::with_writer(OutputStreamWriter::utf8(&mut buffer)),
            &metadata,
        );
        xhtml.start_document().unwrap();
        xhtml.element("p", "Test text").unwrap();
        xhtml.end_document().unwrap();
    }
    assert_eq!("Test text\n", String::from_utf8(buffer).unwrap());
}

fn safe_output(f: impl FnOnce(&mut SafeContentHandler) -> SaxResult) -> String {
    let mut output = WriteOutContentHandler::default();
    {
        let mut safe = SafeContentHandler::new(&mut output);
        f(&mut safe).unwrap();
    }
    output.as_string()
}

// Java: SafeContentHandlerTest#testEmptyInput
#[test]
fn test_empty_input() {
    let out = safe_output(|s| {
        s.characters("")?;
        s.ignorable_whitespace("")
    });
    assert_eq!("", out);
}

// Java: SafeContentHandlerTest#testNormalCharacters
#[test]
fn test_normal_characters() {
    assert_eq!("abc", safe_output(|s| s.characters("abc")));
}

// Java: SafeContentHandlerTest#testNormalWhitespace
#[test]
fn test_normal_whitespace() {
    assert_eq!("abc", safe_output(|s| s.ignorable_whitespace("abc")));
}

// Java: SafeContentHandlerTest#testInvalidCharacters
#[test]
fn test_invalid_characters() {
    let out = safe_output(|s| {
        s.characters("ab\u{07}")?;
        s.characters("a\u{0B}c")?;
        s.characters("\u{19}bc")
    });
    assert_eq!("ab\u{FFFD}a\u{FFFD}c\u{FFFD}bc", out);
}

// Java: SafeContentHandlerTest#testInvalidWhitespace
#[test]
fn test_invalid_whitespace() {
    let out = safe_output(|s| {
        s.ignorable_whitespace("ab\u{0}")?;
        s.ignorable_whitespace("a\u{1}c")?;
        s.ignorable_whitespace("\u{2}bc")
    });
    assert_eq!("ab\u{FFFD}a\u{FFFD}c\u{FFFD}bc", out);
}

// Java: SafeContentHandlerTest#testInvalidSurrogates — not portable: a
// Rust str cannot hold the lone surrogate the test feeds in.

#[test]
fn safe_filters_attribute_values_and_noncharacters() {
    let mut out = ToXmlContentHandler::new();
    {
        let mut safe = SafeContentHandler::new(&mut out);
        let mut a = Attributes::new();
        a.add_attribute("", "ok", "ok", "CDATA", "fine");
        a.add_attribute("", "bad", "bad", "CDATA", "x\u{1}y\u{FFFF}");
        safe.start_element("", "p", "p", &a).unwrap();
        safe.characters("\u{FFFE}\u{10000}").unwrap();
        safe.end_element("", "p", "p").unwrap();
    }
    assert_eq!(
        "<p ok=\"fine\" bad=\"x\u{FFFD}y\u{FFFD}\">\u{FFFD}\u{10000}</p>",
        out.as_string()
    );
}

/// A whole document against Tika 4 on JDK 21 (Docker probe): the `<meta>`
/// list in Java's `Metadata.names()` order (`HashMap`), `title` skipped
/// but `dc:title` kept, `lang` from `Content-Language`, C0/C1 controls
/// replaced in text and attributes, tabs and newlines.
#[test]
fn whole_document_matches_java() {
    let mut m = Metadata::new();
    let keys = [
        "dc:creator",
        "dc:title",
        "title",
        "author",
        "cp:revision",
        "meta:page-count",
        "Content-Language",
        "dcterms:created",
        "zzz",
        "a",
        "b",
        "custom:Length",
        "my-name",
        "pdf:docinfo:producer",
        "xmp:CreatorTool",
        "Last-Modified",
        "Application-Name",
    ];
    for k in keys {
        m.add_str(k, format!("v<{k}").as_str());
    }
    m.add_str("author", "second\u{1}");
    let mut out = ToXmlContentHandler::new();
    {
        let mut x = XhtmlContentHandler::new(&mut out, &m);
        x.start_document().unwrap();
        x.start_element_with("p", "class", "c\u{85}").unwrap();
        x.characters_str("t\u{80}").unwrap();
        x.end_element_named("p").unwrap();
        x.start_element_named("ul").unwrap();
        x.element("li", "i").unwrap();
        x.end_element_named("ul").unwrap();
        x.end_document().unwrap();
    }
    let java = r#"<html lang="v&lt;Content-Language" xmlns="http://www.w3.org/1999/xhtml">\n<head>\n<meta name="cp:revision" content="v&lt;cp:revision" />\n<meta name="a" content="v&lt;a" />\n<meta name="b" content="v&lt;b" />\n<meta name="xmp:CreatorTool" content="v&lt;xmp:CreatorTool" />\n<meta name="my-name" content="v&lt;my-name" />\n<meta name="author" content="v&lt;author" />\n<meta name="author" content="second�" />\n<meta name="custom:Length" content="v&lt;custom:Length" />\n<meta name="dc:creator" content="v&lt;dc:creator" />\n<meta name="dcterms:created" content="v&lt;dcterms:created" />\n<meta name="Last-Modified" content="v&lt;Last-Modified" />\n<meta name="dc:title" content="v&lt;dc:title" />\n<meta name="Application-Name" content="v&lt;Application-Name" />\n<meta name="zzz" content="v&lt;zzz" />\n<meta name="pdf:docinfo:producer" content="v&lt;pdf:docinfo:producer" />\n<meta name="meta:page-count" content="v&lt;meta:page-count" />\n<meta name="Content-Language" content="v&lt;Content-Language" />\n<title>v&lt;dc:title</title>\n</head>\n<body><p class="c�">t�</p>\n<ul>	<li>i</li>\n</ul>\n</body></html>"#;
    assert_eq!(java.replace(r"\n", "\n"), out.as_string());
}

#[test]
fn frameset_document_matches_java() {
    let m = Metadata::new();
    let mut out = ToXmlContentHandler::new();
    {
        let mut x = XhtmlContentHandler::new(&mut out, &m);
        x.start_document().unwrap();
        x.start_element_named("frameset").unwrap();
        x.element("frame", "x").unwrap();
        x.end_element_named("frameset").unwrap();
        x.end_document().unwrap();
    }
    assert_eq!(
        "<html xmlns=\"http://www.w3.org/1999/xhtml\">\n<head>\n<title></title>\n</head>\n\
         <frameset>\t<frame>x</frame></frameset></html>",
        out.as_string()
    );
}

// Java: BodyContentHandlerTest#testLimit
#[test]
fn test_limit() {
    // TIKA-2668; the limit is 16 to cover the head's metadata (each field
    // adds a newline)
    use std::sync::Arc;

    use common::mock::{MockParser, TEST_MIME_TYPES, test_document};
    use tika_core::detect::DefaultDetector;
    use tika_core::error::TikaError;
    use tika_core::io::TikaInputStream;
    use tika_core::parser::{AutoDetectParser, Parser};
    use tika_core::sax::WriteOutContentHandler;

    let parser = AutoDetectParser::with_detector_and_parsers(
        Arc::new(DefaultDetector::with_mime_types(Arc::clone(
            &TEST_MIME_TYPES,
        ))),
        vec![Arc::new(MockParser::new())],
    );
    let mut handler = WriteOutContentHandler::with_limit(16);
    let mut tis = TikaInputStream::from_path(&test_document("example.xml")).unwrap();
    if let Err(e) = parser.parse(
        &mut tis,
        &mut handler,
        &mut Metadata::new(),
        &mut ParseContext::new(),
    ) {
        // tryToFindIllegalStateException: only that one fails the test
        let mut cur: Option<&(dyn std::error::Error + 'static)> = Some(&e);
        while let Some(t) = cur {
            if let Some(TikaError::Runtime { class_name, .. }) = t.downcast_ref::<TikaError>() {
                assert_ne!(&"java.lang.IllegalStateException", class_name, "{e:?}");
            }
            cur = t.source();
        }
    }
    assert_eq!("hello wo", handler.as_string().trim());
}
