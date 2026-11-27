// SPDX-License-Identifier: Apache-2.0

//! Port of `SerializerTest`, plus the serializing handlers' behaviour
//! beyond it (namespaces, `<style>`/`<script>`, write limits, tee, text
//! filter, decorator error routing). Expected strings for the extras come
//! from Tika 4 on JDK 21 (a probe run in Docker).

use std::cell::RefCell;
use std::rc::Rc;

use tika_core::config::OutputLimits;
use tika_core::error::TikaError;
use tika_core::java::io::{StringWriter, Writer};
use tika_core::parser::ParseContext;
use tika_core::sax::{
    Attributes, ContentHandler, ContentHandlerDecorator, DefaultHandler, SaxResult,
    TeeContentHandler, TextContentHandler, ToHtmlContentHandler, ToTextContentHandler,
    ToXmlContentHandler, WriteLimiter, WriteOutContentHandler,
};

fn assert_start_document(expected: &str, mut handler: impl ContentHandler) {
    handler.start_document().unwrap();
    assert_eq!(expected, handler.as_string());
}

fn assert_characters(expected: &str, mut handler: impl ContentHandler) {
    handler.characters("content").unwrap();
    assert_eq!(expected, handler.as_string());
}

fn assert_character_escaping(expected: &str, mut handler: impl ContentHandler) {
    handler.characters("<&\">").unwrap();
    assert_eq!(expected, handler.as_string());
}

fn assert_ignorable_whitespace(expected: &str, mut handler: impl ContentHandler) {
    handler.ignorable_whitespace(" \t\r\n").unwrap();
    assert_eq!(expected, handler.as_string());
}

fn assert_empty_element(expected: &str, mut handler: impl ContentHandler) {
    let attributes = Attributes::new();
    handler.start_element("", "br", "br", &attributes).unwrap();
    handler.end_element("", "br", "br").unwrap();
    assert_eq!(expected, handler.as_string());
}

fn assert_empty_element_with_attributes(expected: &str, mut handler: impl ContentHandler) {
    let mut attributes = Attributes::new();
    attributes.add_attribute("", "name", "name", "CDATA", "foo");
    attributes.add_attribute("", "value", "value", "CDATA", "bar");
    handler
        .start_element("", "meta", "meta", &attributes)
        .unwrap();
    handler.end_element("", "meta", "meta").unwrap();
    assert_eq!(expected, handler.as_string());
}

fn assert_empty_element_with_attribute_escaping(expected: &str, mut handler: impl ContentHandler) {
    let mut attributes = Attributes::new();
    attributes.add_attribute("", "class", "class", "CDATA", "<&\">");
    handler.start_element("", "p", "p", &attributes).unwrap();
    handler.end_element("", "p", "p").unwrap();
    assert_eq!(expected, handler.as_string());
}

fn assert_element(expected: &str, mut handler: impl ContentHandler) {
    let attributes = Attributes::new();
    handler.start_element("", "p", "p", &attributes).unwrap();
    handler.characters("content").unwrap();
    handler.end_element("", "p", "p").unwrap();
    assert_eq!(expected, handler.as_string());
}

fn assert_element_with_attributes(expected: &str, mut handler: impl ContentHandler) {
    let mut attributes = Attributes::new();
    attributes.add_attribute("", "class", "class", "CDATA", "test");
    handler.start_element("", "p", "p", &attributes).unwrap();
    handler.characters("content").unwrap();
    handler.end_element("", "p", "p").unwrap();
    assert_eq!(expected, handler.as_string());
}

// Java: SerializerTest#testToTextContentHandler
#[test]
fn test_to_text_content_handler() {
    assert_start_document("", ToTextContentHandler::new());
    assert_characters("content", ToTextContentHandler::new());
    assert_character_escaping("<&\">", ToTextContentHandler::new());
    assert_ignorable_whitespace(" \t\r\n", ToTextContentHandler::new());
    assert_empty_element("", ToTextContentHandler::new());
    assert_empty_element_with_attributes("", ToTextContentHandler::new());
    assert_empty_element_with_attribute_escaping("", ToTextContentHandler::new());
    assert_element("content", ToTextContentHandler::new());
    assert_element_with_attributes("content", ToTextContentHandler::new());
}

// Java: SerializerTest#testToXMLContentHandler
#[test]
fn test_to_xml_content_handler() {
    assert_start_document("", ToXmlContentHandler::new());
    assert_start_document(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        ToXmlContentHandler::with_encoding("UTF-8"),
    );
    assert_characters("content", ToXmlContentHandler::new());
    assert_character_escaping("&lt;&amp;\"&gt;", ToXmlContentHandler::new());
    assert_ignorable_whitespace(" \t\r\n", ToXmlContentHandler::new());
    assert_empty_element("<br />", ToXmlContentHandler::new());
    assert_empty_element_with_attributes(
        "<meta name=\"foo\" value=\"bar\" />",
        ToXmlContentHandler::new(),
    );
    assert_empty_element_with_attribute_escaping(
        "<p class=\"&lt;&amp;&quot;&gt;\" />",
        ToXmlContentHandler::new(),
    );
    assert_element("<p>content</p>", ToXmlContentHandler::new());
    assert_element_with_attributes("<p class=\"test\">content</p>", ToXmlContentHandler::new());
}

// Java: SerializerTest#testToHTMLContentHandler
#[test]
fn test_to_html_content_handler() {
    assert_start_document("", ToHtmlContentHandler::new());
    assert_characters("content", ToHtmlContentHandler::new());
    assert_character_escaping("&lt;&amp;\"&gt;", ToHtmlContentHandler::new());
    assert_ignorable_whitespace(" \t\r\n", ToHtmlContentHandler::new());
    assert_empty_element("<br>", ToHtmlContentHandler::new());
    assert_empty_element_with_attributes(
        "<meta name=\"foo\" value=\"bar\">",
        ToHtmlContentHandler::new(),
    );
    assert_empty_element_with_attribute_escaping(
        "<p class=\"&lt;&amp;&quot;&gt;\"></p>",
        ToHtmlContentHandler::new(),
    );
    assert_element("<p>content</p>", ToHtmlContentHandler::new());
    assert_element_with_attributes("<p class=\"test\">content</p>", ToHtmlContentHandler::new());
}

fn atts(triples: &[(&str, &str, &str)]) -> Attributes {
    let mut a = Attributes::new();
    for (uri, local, value) in triples {
        a.add_attribute(uri, local, local, "CDATA", value);
    }
    a
}

const XHTML: &str = "http://www.w3.org/1999/xhtml";
const DC: &str = "http://purl.org/dc/elements/1.1/";

/// Declarations in Java `HashMap` order, a re-declaration of an in-scope
/// prefix dropped, escaping in attributes and text, a non-BMP char, and an
/// undeclared namespace (the `<` is already out when the error comes).
fn namespaces(h: &mut dyn ContentHandler) -> String {
    h.start_document().unwrap();
    h.start_prefix_mapping("", XHTML).unwrap();
    h.start_prefix_mapping("dc", DC).unwrap();
    h.start_prefix_mapping("x", "urn:x").unwrap();
    h.start_element(XHTML, "html", "html", &atts(&[("urn:x", "a", "1<\"2")]))
        .unwrap();
    h.start_prefix_mapping("dc", DC).unwrap();
    h.start_prefix_mapping("y", "urn:y").unwrap();
    h.start_element("urn:y", "meta", "y:meta", &atts(&[(DC, "title", "t")]))
        .unwrap();
    h.end_element("urn:y", "meta", "y:meta").unwrap();
    h.start_element(XHTML, "p", "p", &Attributes::new())
        .unwrap();
    h.characters("a&b>c😀").unwrap();
    h.end_element(XHTML, "p", "p").unwrap();
    h.ignorable_whitespace("\n").unwrap();
    let e = h
        .start_element("urn:none", "q", "q", &Attributes::new())
        .unwrap_err();
    assert_eq!("Namespace urn:none not declared", e.to_string());
    h.end_element(XHTML, "html", "html").unwrap();
    h.end_document().unwrap();
    h.as_string()
}

#[test]
fn xml_namespaces_match_java() {
    let mut h = ToXmlContentHandler::with_encoding("UTF-8");
    assert_eq!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<html x:a=\"1&lt;&quot;2\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns=\"http://www.w3.org/1999/xhtml\" \
         xmlns:x=\"urn:x\"><y:meta dc:title=\"t\" xmlns:y=\"urn:y\" />\
         <p>a&amp;b&gt;c😀</p>\n<</html>",
        namespaces(&mut h)
    );
}

#[test]
fn html_namespaces_match_java() {
    let mut h = ToHtmlContentHandler::new();
    assert_eq!(
        "<html x:a=\"1&lt;&quot;2\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
         xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:x=\"urn:x\">\
         <y:meta dc:title=\"t\" xmlns:y=\"urn:y\"><p>a&amp;b&gt;c😀</p>\n<</html>",
        namespaces(&mut h)
    );
}

/// Java quirk: `ToHTMLContentHandler` never pops a void element, so its
/// declarations stay in scope for what follows; the XML handler pops it.
#[test]
fn html_void_element_keeps_its_scope() {
    fn run(h: &mut dyn ContentHandler) -> SaxResult {
        h.start_prefix_mapping("v", "urn:v")?;
        h.start_element("", "br", "br", &Attributes::new())?;
        h.end_element("", "br", "br")?;
        h.start_element("urn:v", "i", "v:i", &Attributes::new())?;
        h.end_element("urn:v", "i", "v:i")
    }
    let mut xml = ToXmlContentHandler::new();
    let e = run(&mut xml).unwrap_err();
    assert_eq!("Namespace urn:v not declared", e.to_string());
    assert_eq!("<br xmlns:v=\"urn:v\" /><", xml.as_string());

    let mut html = ToHtmlContentHandler::new();
    run(&mut html).unwrap();
    assert_eq!("<br xmlns:v=\"urn:v\"><v:i></v:i>", html.as_string());
}

#[test]
#[should_panic(expected = "\"this.currentElement\" is null")]
fn xml_end_element_without_start_panics() {
    let _ = ToXmlContentHandler::new().end_element("", "p", "p");
}

#[test]
fn to_xml_into_stream_with_encoding() {
    let mut out = Vec::new();
    {
        let mut h = ToXmlContentHandler::with_stream(&mut out, "ISO-8859-1").unwrap();
        h.start_document().unwrap();
        h.start_element("", "p", "p", &Attributes::new()).unwrap();
        h.characters("é€").unwrap();
        h.end_element("", "p", "p").unwrap();
        h.end_document().unwrap();
        // Java's toString would be Object's here
        assert_eq!("", h.as_string());
    }
    assert_eq!(
        b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n<p>\xe9?</p>".to_vec(),
        out
    );
    let e = ToXmlContentHandler::with_stream(Vec::new(), "no-such-charset").unwrap_err();
    assert_eq!("no-such-charset", e.to_string());
}

#[test]
fn text_skips_style_and_script() {
    let mut t = ToTextContentHandler::new();
    let none = Attributes::new();
    t.characters("a").unwrap();
    t.start_element("", "style", "Style", &none).unwrap();
    t.characters("b").unwrap();
    t.start_element("", "script", "SCRIPT", &none).unwrap();
    t.end_element("", "style", "STYLE").unwrap();
    t.characters("c").unwrap();
    t.end_element("", "script", "script").unwrap();
    t.characters("d").unwrap();
    assert_eq!("ad", t.as_string());
}

/// A writer that fails every write.
struct Broken;

impl Writer for Broken {
    fn write_str(&mut self, _s: &str) -> std::io::Result<()> {
        Err(std::io::Error::other("disk full"))
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::Error::other("disk gone"))
    }
}

#[test]
fn text_writer_errors_are_sax_errors() {
    let mut t = ToTextContentHandler::with_writer(Broken);
    let e = t.characters("abc").unwrap_err();
    assert!(matches!(e, TikaError::Sax { .. }));
    assert_eq!("Error writing: abc", e.to_string());
    let e = t.end_document().unwrap_err();
    assert_eq!("Error flushing character output", e.to_string());
}

/// Write limits against Java, over chunks `abc`, `de`, `😀f`, `gh`: `.`
/// for a chunk that passed, `!` for `WriteLimitReachedException`, then
/// the text written.
#[test]
fn write_limits_match_java() {
    let cases: &[(i32, &str, &str)] = &[
        (-1, "....", "abcde😀fgh"),
        (0, "!...", ""),
        (3, ".!..", "abc"),
        (4, ".!..", "abcd"),
        (5, "..!.", "abcde"),
        // Java writes the lone high surrogate here; whole chars only in Rust
        (6, "..!.", "abcde"),
        (8, "...!", "abcde😀f"),
    ];
    for &(limit, events, text) in cases {
        for throw in [true, false] {
            let ctx = ParseContext::new();
            let mut w = WriteOutContentHandler::with_options(
                ToTextContentHandler::new(),
                limit,
                throw,
                Some(&ctx),
            );
            let mut ev = String::new();
            for chunk in ["abc", "de", "😀f", "gh"] {
                match w.characters(chunk) {
                    Ok(()) => ev.push('.'),
                    Err(TikaError::WriteLimitReached { write_limit }) => {
                        assert_eq!(limit, write_limit);
                        ev.push('!');
                    }
                    Err(e) => panic!("{e}"),
                }
            }
            let expected_events = if throw {
                events.to_string()
            } else {
                "....".to_string()
            };
            assert_eq!(expected_events, ev, "limit {limit} throw {throw}");
            assert_eq!(text, w.as_string(), "limit {limit} throw {throw}");
            assert_eq!(limit != -1 && limit < 10, w.is_write_limit_reached());
        }
    }
}

#[test]
fn write_out_constructors() {
    let mut w = WriteOutContentHandler::default();
    assert_eq!(100_000, w.get_write_limit());
    assert!(w.is_throw_on_write_limit_reached());
    w.ignorable_whitespace(" x ").unwrap();
    assert_eq!(" x ", w.as_string());

    let mut sw = StringWriter::new();
    {
        let mut w = WriteOutContentHandler::with_writer(&mut sw, 2);
        assert!(matches!(
            w.ignorable_whitespace("   "),
            Err(TikaError::WriteLimitReached { write_limit: 2 })
        ));
    }
    assert_eq!("  ", sw.as_str());

    // newInstance: the context's OutputLimits (default: unlimited, no throw)
    let w = WriteOutContentHandler::new_instance(DefaultHandler, None);
    assert_eq!(-1, w.get_write_limit());
    assert!(!w.is_throw_on_write_limit_reached());
    let mut ctx = ParseContext::new();
    ctx.set(Some(OutputLimits::new(7, true, 100, 1_000_000, 1000)));
    let w = WriteOutContentHandler::new_instance(DefaultHandler, Some(&ctx));
    assert_eq!(7, w.get_write_limit());
    assert!(w.is_throw_on_write_limit_reached());
}

#[test]
fn tee_sends_every_event_to_each_handler() {
    let mut tee = TeeContentHandler::new(vec![
        Box::new(ToTextContentHandler::new()),
        Box::new(ToXmlContentHandler::new()),
    ]);
    assert_element("", &mut tee);
    let outputs: Vec<String> = tee.handlers().iter().map(|h| h.as_string()).collect();
    assert_eq!(vec!["content", "<p>content</p>"], outputs);

    // the first error stops the event
    let mut sw = StringWriter::new();
    let mut tee = TeeContentHandler::new(vec![
        Box::new(ToTextContentHandler::with_writer(Broken)),
        Box::new(ToTextContentHandler::with_writer(&mut sw)),
    ]);
    assert!(tee.characters("x").is_err());
    drop(tee);
    assert_eq!("", sw.as_str());
}

#[test]
fn text_handler_drops_markup() {
    let mut inner = ToTextContentHandler::new();
    {
        let mut th = TextContentHandler::with_spaces(&mut inner, true);
        let none = Attributes::new();
        th.start_element("", "p", "p", &none).unwrap();
        th.characters("x").unwrap();
        th.end_element("", "p", "p").unwrap();
        th.start_element("", "p", "p", &none).unwrap();
        th.characters("y").unwrap();
        assert_eq!(" x y", th.as_string());
    }
    let mut xml = ToXmlContentHandler::new();
    let mut th = TextContentHandler::new(&mut xml);
    assert_element("content", &mut th);
}

/// Records events and errors, to watch the decorator's routing.
#[derive(Default)]
struct Recorder {
    log: Rc<RefCell<Vec<String>>>,
    fail: bool,
}

impl ContentHandler for Recorder {
    fn characters(&mut self, ch: &str) -> SaxResult {
        self.log.borrow_mut().push(format!("chars {ch}"));
        if self.fail {
            Err(TikaError::sax("boom"))
        } else {
            Ok(())
        }
    }
    fn as_string(&self) -> String {
        "recorder".to_string()
    }
}

/// A decorator that swallows errors (Java: an override of
/// `handleException`).
struct Swallow<'a>(ContentHandlerDecorator<'a>, Rc<RefCell<Vec<String>>>);

impl ContentHandler for Swallow<'_> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut self.0)
    }
    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(&self.0)
    }
    fn handle_exception(&mut self, e: TikaError) -> SaxResult {
        self.1.borrow_mut().push(format!("swallowed {e}"));
        Ok(())
    }
}

#[test]
fn decorator_forwards_and_routes_errors() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut d = ContentHandlerDecorator::new(Recorder {
        log: Rc::clone(&log),
        fail: true,
    });
    assert_eq!("recorder", d.as_string());
    assert_eq!("boom", d.characters("a").unwrap_err().to_string());
    // events the recorder does not handle are no-ops
    d.start_document().unwrap();
    d.start_element("", "p", "p", &Attributes::new()).unwrap();

    // the inner decorator catches its delegate's error; the outer sees none
    let inner = Swallow(
        ContentHandlerDecorator::new(Recorder {
            log: Rc::clone(&log),
            fail: true,
        }),
        Rc::clone(&log),
    );
    let mut outer = ContentHandlerDecorator::new(inner);
    outer.characters("b").unwrap();
    assert_eq!(vec!["chars a", "chars b", "swallowed boom"], *log.borrow());

    let mut d = ContentHandlerDecorator::default();
    d.characters("x").unwrap();
    assert_eq!("", d.as_string());
    d.set_content_handler(ToTextContentHandler::new());
    d.characters("y").unwrap();
    assert_eq!("y", d.as_string());
}

#[test]
fn non_throwing_limit_is_recorded_in_the_parse_record() {
    use tika_core::parser::ParseRecord;
    let mut ctx = ParseContext::new();
    let record = ParseRecord::new();
    ctx.set(Some(record.clone()));
    let mut w =
        WriteOutContentHandler::with_options(ToTextContentHandler::new(), 2, false, Some(&ctx));
    w.characters("abc").unwrap();
    assert!(record.is_write_limit_reached());
}
