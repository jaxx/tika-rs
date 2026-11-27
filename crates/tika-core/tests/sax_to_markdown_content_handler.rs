// SPDX-License-Identifier: Apache-2.0

//! Port of `ToMarkdownContentHandlerTest`. Java renders the Markdown back
//! to HTML with commonmark-java (core spec, no extensions); here
//! `pulldown-cmark` without extensions does. The fuzz inputs draw Unicode
//! scalar values (a Rust string holds no unpaired surrogates), from a
//! seeded generator in place of `java.util.Random`.

use std::cell::RefCell;
use std::io;
use std::rc::Rc;

use fancy_regex::Regex;
use tika_core::java::io::Writer;
use tika_core::sax::{
    Attributes, BasicContentHandlerFactory, ContentHandler, ContentHandlerFactory, HandlerType,
    ToMarkdownContentHandler,
};

const XHTML: &str = "http://www.w3.org/1999/xhtml";
const MAX_NESTING: usize = ToMarkdownContentHandler::MAX_NESTING;

fn start_element(h: &mut dyn ContentHandler, name: impl AsRef<str>) {
    let name = name.as_ref();
    h.start_element(XHTML, name, name, &Attributes::new())
        .unwrap();
}

fn start_element_attr(
    h: &mut dyn ContentHandler,
    name: &str,
    attr_name: &str,
    attr_value: impl AsRef<str>,
) {
    let mut atts = Attributes::new();
    atts.add_attribute("", attr_name, attr_name, "CDATA", attr_value.as_ref());
    h.start_element(XHTML, name, name, &atts).unwrap();
}

fn start_element_atts(h: &mut dyn ContentHandler, name: &str, atts: &Attributes) {
    h.start_element(XHTML, name, name, atts).unwrap();
}

fn end_element(h: &mut dyn ContentHandler, name: impl AsRef<str>) {
    let name = name.as_ref();
    h.end_element(XHTML, name, name).unwrap();
}

fn chars(h: &mut dyn ContentHandler, text: impl AsRef<str>) {
    h.characters(text.as_ref()).unwrap();
}

/// Renders the events, which must not fail (Java: `assertDoesNotThrow`).
fn render_no_throw(_label: &str, events: impl FnOnce(&mut dyn ContentHandler)) -> String {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();
    events(&mut handler);
    handler.end_document().unwrap();
    handler.as_string()
}

/// A compact event script: `"ul"` opens, `"/ul"` closes, `"#text"` is
/// character data; `"a"` and `"img"` get placeholder attributes; `"td
/// colspan=2"` carries attributes.
fn script(h: &mut dyn ContentHandler, ops: &[&str]) {
    for op in ops {
        if let Some(name) = op.strip_prefix('/') {
            end_element(h, name);
        } else if let Some(text) = op.strip_prefix('#') {
            chars(h, text);
        } else if *op == "a" {
            start_element_attr(h, "a", "href", "http://e");
        } else if *op == "img" {
            let mut atts = Attributes::new();
            atts.add_attribute("", "src", "src", "CDATA", "i.png");
            atts.add_attribute("", "alt", "alt", "CDATA", "alt");
            start_element_atts(h, "img", &atts);
        } else if op.contains(' ') {
            let mut parts = op.split(' ');
            let name = parts.next().unwrap();
            let mut atts = Attributes::new();
            for kv in parts {
                let (k, v) = kv.split_once('=').unwrap();
                atts.add_attribute("", k, k, "CDATA", v);
            }
            start_element_atts(h, name, &atts);
        } else {
            start_element(h, op);
        }
    }
}

fn assert_contains(needle: impl AsRef<str>, haystack: impl AsRef<str>) {
    let (needle, haystack) = (needle.as_ref(), haystack.as_ref());
    assert!(
        haystack.contains(needle),
        "Expected to find '{needle}' in: {haystack}"
    );
}

/// Java: commonmark-java's `HtmlRenderer` over its `Parser` (no
/// extensions).
fn render_html(md: impl AsRef<str>) -> String {
    let md = md.as_ref();
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, pulldown_cmark::Parser::new(md));
    html
}

fn math_markdown(tex: &str) -> String {
    math_markdown_after(tex, "")
}

fn math_markdown_after(tex: &str, after: &str) -> String {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();
    start_element(&mut handler, "p");
    start_element_attr(&mut handler, "span", "class", "math inline");
    chars(&mut handler, tex);
    end_element(&mut handler, "span");
    if !after.is_empty() {
        chars(&mut handler, after);
    }
    end_element(&mut handler, "p");
    handler.end_document().unwrap();
    handler.as_string()
}

/// A seeded xorshift generator (Java: `java.util.Random`).
struct Rng(u64);

impl Rng {
    fn new() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos() as u64;
        Rng(seed | 1)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn next_int(&mut self, bound: usize) -> usize {
        (self.next_u64() % bound as u64) as usize
    }

    fn next_bool(&mut self) -> bool {
        self.next_u64() & 1 == 1
    }
}

/// Up to 31 random BMP scalar values: control characters and
/// non-characters included.
fn random_text(rng: &mut Rng) -> String {
    let n = rng.next_int(32);
    (0..n)
        .filter_map(|_| char::from_u32(rng.next_int(0x10000) as u32))
        .collect()
}

fn random_pieces(r: &mut Rng, pieces: &[&str], n: usize) -> String {
    (0..n).map(|_| pieces[r.next_int(pieces.len())]).collect()
}

/// A `StringWriter` the test can read while the handler holds it.
#[derive(Clone, Default)]
struct SharedWriter(Rc<RefCell<String>>);

impl Writer for SharedWriter {
    fn write_str(&mut self, s: &str) -> io::Result<()> {
        self.0.borrow_mut().push_str(s);
        Ok(())
    }
}

impl SharedWriter {
    fn content(&self) -> String {
        self.0.borrow().clone()
    }
}

/// A `ByteArrayOutputStream` the test can read while the handler holds it.
#[derive(Clone, Default)]
struct SharedStream(Rc<RefCell<Vec<u8>>>);

impl io::Write for SharedStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

// Java: ToMarkdownContentHandlerTest#testHeadings
#[test]
fn test_headings() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "h1");
    chars(&mut handler, "Title");
    end_element(&mut handler, "h1");

    start_element(&mut handler, "h2");
    chars(&mut handler, "Subtitle");
    end_element(&mut handler, "h2");

    start_element(&mut handler, "h3");
    chars(&mut handler, "Section");
    end_element(&mut handler, "h3");

    handler.end_document().unwrap();

    let result = handler.as_string();
    assert!(result.contains("# Title"));
    assert!(result.contains("## Subtitle"));
    assert!(result.contains("### Section"));
}

// Java: ToMarkdownContentHandlerTest#testAllHeadingLevels
#[test]
fn test_all_heading_levels() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    for i in 1..=6 {
        start_element(&mut handler, format!("h{i}"));
        chars(&mut handler, format!("H{i}"));
        end_element(&mut handler, format!("h{i}"));
    }

    handler.end_document().unwrap();

    let result = handler.as_string();
    assert!(result.contains("# H1"));
    assert!(result.contains("## H2"));
    assert!(result.contains("### H3"));
    assert!(result.contains("#### H4"));
    assert!(result.contains("##### H5"));
    assert!(result.contains("###### H6"));
}

// Java: ToMarkdownContentHandlerTest#testParagraphs
#[test]
fn test_paragraphs() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "p");
    chars(&mut handler, "First paragraph.");
    end_element(&mut handler, "p");

    start_element(&mut handler, "p");
    chars(&mut handler, "Second paragraph.");
    end_element(&mut handler, "p");

    handler.end_document().unwrap();

    let result = handler.as_string();
    assert!(result.contains("First paragraph."));
    assert!(result.contains("Second paragraph."));
    // Paragraphs should be separated by blank line
    assert!(result.contains("First paragraph.\n\nSecond paragraph."));
}

// Java: ToMarkdownContentHandlerTest#testBold
#[test]
fn test_bold() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "p");
    chars(&mut handler, "This is ");
    start_element(&mut handler, "b");
    chars(&mut handler, "bold");
    end_element(&mut handler, "b");
    chars(&mut handler, " text.");
    end_element(&mut handler, "p");

    handler.end_document().unwrap();

    let result = handler.as_string();
    assert!(result.contains("**bold**"));
}

// Java: ToMarkdownContentHandlerTest#testStrong
#[test]
fn test_strong() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "p");
    start_element(&mut handler, "strong");
    chars(&mut handler, "strong");
    end_element(&mut handler, "strong");
    end_element(&mut handler, "p");

    handler.end_document().unwrap();

    assert!(handler.as_string().contains("**strong**"));
}

// Java: ToMarkdownContentHandlerTest#testItalic
#[test]
fn test_italic() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "p");
    chars(&mut handler, "This is ");
    start_element(&mut handler, "i");
    chars(&mut handler, "italic");
    end_element(&mut handler, "i");
    chars(&mut handler, " text.");
    end_element(&mut handler, "p");

    handler.end_document().unwrap();

    assert!(handler.as_string().contains("*italic*"));
}

// Java: ToMarkdownContentHandlerTest#testEmphasis
#[test]
fn test_emphasis() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "p");
    start_element(&mut handler, "em");
    chars(&mut handler, "emphasized");
    end_element(&mut handler, "em");
    end_element(&mut handler, "p");

    handler.end_document().unwrap();

    assert!(handler.as_string().contains("*emphasized*"));
}

// Java: ToMarkdownContentHandlerTest#testLink
#[test]
fn test_link() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "p");
    chars(&mut handler, "Click ");
    start_element_attr(&mut handler, "a", "href", "https://example.com");
    chars(&mut handler, "here");
    end_element(&mut handler, "a");
    chars(&mut handler, " for more.");
    end_element(&mut handler, "p");

    handler.end_document().unwrap();

    assert!(handler.as_string().contains("[here](https://example.com)"));
}

// Java: ToMarkdownContentHandlerTest#testImage
#[test]
fn test_image() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "p");
    let mut atts = Attributes::new();
    atts.add_attribute("", "alt", "alt", "CDATA", "A photo");
    atts.add_attribute("", "src", "src", "CDATA", "photo.jpg");
    start_element_atts(&mut handler, "img", &atts);
    end_element(&mut handler, "img");
    end_element(&mut handler, "p");

    handler.end_document().unwrap();

    assert!(handler.as_string().contains("![A photo](photo.jpg)"));
}

// Java: ToMarkdownContentHandlerTest#testUnorderedList
#[test]
fn test_unordered_list() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "ul");
    start_element(&mut handler, "li");
    chars(&mut handler, "Apple");
    end_element(&mut handler, "li");
    start_element(&mut handler, "li");
    chars(&mut handler, "Banana");
    end_element(&mut handler, "li");
    start_element(&mut handler, "li");
    chars(&mut handler, "Cherry");
    end_element(&mut handler, "li");
    end_element(&mut handler, "ul");

    handler.end_document().unwrap();

    let result = handler.as_string();
    assert!(result.contains("- Apple"));
    assert!(result.contains("- Banana"));
    assert!(result.contains("- Cherry"));
}

// Java: ToMarkdownContentHandlerTest#testOrderedList
#[test]
fn test_ordered_list() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "ol");
    start_element(&mut handler, "li");
    chars(&mut handler, "First");
    end_element(&mut handler, "li");
    start_element(&mut handler, "li");
    chars(&mut handler, "Second");
    end_element(&mut handler, "li");
    start_element(&mut handler, "li");
    chars(&mut handler, "Third");
    end_element(&mut handler, "li");
    end_element(&mut handler, "ol");

    handler.end_document().unwrap();

    let result = handler.as_string();
    assert!(result.contains("1. First"));
    assert!(result.contains("2. Second"));
    assert!(result.contains("3. Third"));
}

// Java: ToMarkdownContentHandlerTest#testNestedLists
#[test]
fn test_nested_lists() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "ul");
    start_element(&mut handler, "li");
    chars(&mut handler, "Fruit");

    start_element(&mut handler, "ul");
    start_element(&mut handler, "li");
    chars(&mut handler, "Apple");
    end_element(&mut handler, "li");
    start_element(&mut handler, "li");
    chars(&mut handler, "Banana");
    end_element(&mut handler, "li");
    end_element(&mut handler, "ul");

    end_element(&mut handler, "li");
    start_element(&mut handler, "li");
    chars(&mut handler, "Vegetable");
    end_element(&mut handler, "li");
    end_element(&mut handler, "ul");

    handler.end_document().unwrap();

    let result = handler.as_string();
    assert!(result.contains("- Fruit"));
    assert!(result.contains("  - Apple"));
    assert!(result.contains("  - Banana"));
    assert!(result.contains("- Vegetable"));
}

// Java: ToMarkdownContentHandlerTest#testTable
#[test]
fn test_table() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "table");

    // Header row
    start_element(&mut handler, "tr");
    start_element(&mut handler, "th");
    chars(&mut handler, "Name");
    end_element(&mut handler, "th");
    start_element(&mut handler, "th");
    chars(&mut handler, "Age");
    end_element(&mut handler, "th");
    end_element(&mut handler, "tr");

    // Data row
    start_element(&mut handler, "tr");
    start_element(&mut handler, "td");
    chars(&mut handler, "Alice");
    end_element(&mut handler, "td");
    start_element(&mut handler, "td");
    chars(&mut handler, "30");
    end_element(&mut handler, "td");
    end_element(&mut handler, "tr");

    end_element(&mut handler, "table");

    handler.end_document().unwrap();

    let result = handler.as_string();
    assert!(result.contains("|Name|Age|"));
    assert!(result.contains("|---|---|"));
    assert!(result.contains("|Alice|30|"));
}

// Java: ToMarkdownContentHandlerTest#testFencedCodeBlock
#[test]
fn test_fenced_code_block() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "pre");
    start_element(&mut handler, "code");
    chars(&mut handler, "let x = 42;");
    end_element(&mut handler, "code");
    end_element(&mut handler, "pre");

    handler.end_document().unwrap();

    let result = handler.as_string();
    assert!(result.contains("```\n"));
    assert!(result.contains("let x = 42;"));
    assert!(result.contains("\n```"));
}

// Java: ToMarkdownContentHandlerTest#testFenceInCodeBlockCannotCloseIt
#[test]
fn test_fence_in_code_block_cannot_close_it() {
    for container in ["", "li", "blockquote"] {
        for fence in ["```", "````", "   ```", "```js"] {
            let mut handler = ToMarkdownContentHandler::new();
            handler.start_document().unwrap();
            if container == "li" {
                start_element(&mut handler, "ul");
            }
            if !container.is_empty() {
                start_element(&mut handler, container);
            }
            start_element(&mut handler, "pre");
            chars(
                &mut handler,
                format!("a\n{fence}\n<img src=x onerror=alert(1)>\n"),
            );
            end_element(&mut handler, "pre");
            if !container.is_empty() {
                end_element(&mut handler, container);
            }
            if container == "li" {
                end_element(&mut handler, "ul");
            }
            handler.end_document().unwrap();

            let md = handler.as_string();
            let html = render_html(&md);
            assert!(!html.contains("<img"), "{}", md);
            assert_contains("&lt;img src=x onerror=alert(1)&gt;", &html);
        }
    }
}

// Java: ToMarkdownContentHandlerTest#testPlusAtLineStartIsNotAList
#[test]
fn test_plus_at_line_start_is_not_a_list() {
    for container in ["p", "li", "blockquote"] {
        let mut handler = ToMarkdownContentHandler::new();
        handler.start_document().unwrap();
        if container == "li" {
            start_element(&mut handler, "ul");
        }
        start_element(&mut handler, container);
        chars(&mut handler, "+ not a list");
        end_element(&mut handler, container);
        if container == "li" {
            end_element(&mut handler, "ul");
        }
        handler.end_document().unwrap();

        let md = handler.as_string();
        let html = render_html(&md);
        assert_contains("+ not a list", &html);
        assert!(!html.contains("<li>not a list"), "{}", md);
    }
}

// Java: ToMarkdownContentHandlerTest#testDeepNestingIsCappedWithoutLosingText
#[test]
fn test_deep_nesting_is_capped_without_losing_text() {
    for element in ["blockquote", "ul", "b", "s", "a"] {
        deep_nesting_is_capped_without_losing_text(element);
    }
}

fn deep_nesting_is_capped_without_losing_text(element: &str) {
    let depth = 20_000;
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();
    let inline = element != "blockquote" && element != "ul";
    if inline {
        start_element(&mut handler, "p");
    }
    for i in 0..depth {
        start_element(&mut handler, element);
        if element == "ul" {
            start_element(&mut handler, "li");
        }
        chars(&mut handler, format!("w{i} "));
    }
    for _ in 0..depth {
        if element == "ul" {
            end_element(&mut handler, "li");
        }
        end_element(&mut handler, element);
    }
    if inline {
        end_element(&mut handler, "p");
    }
    chars(&mut handler, "after");
    handler.end_document().unwrap();

    let md = handler.as_string();
    // the cap keeps each line's container prefix short: output stays linear in the input
    assert!(md.len() < depth * 400, "markdown length {}", md.len());
    let text = render_html(&md);
    for i in [0, 63, 64, 19_999] {
        assert_contains(format!("w{i}"), &text);
    }
    assert_contains("after", &text);
}

// Java: ToMarkdownContentHandlerTest#testEmptyFlattenedInlineKeepsLaterText
#[test]
fn test_empty_flattened_inline_keeps_later_text() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();
    start_element(&mut handler, "p");
    let depth = MAX_NESTING + 6;
    for _ in 0..depth {
        start_element(&mut handler, "b");
    }
    end_element(&mut handler, "b");
    chars(&mut handler, "kept");
    for _ in 1..depth {
        end_element(&mut handler, "b");
    }
    end_element(&mut handler, "p");
    handler.end_document().unwrap();

    assert_contains("kept", handler.as_string());
}

// Java: ToMarkdownContentHandlerTest#testFlattenedInlineDoesNotSplitParagraph
#[test]
fn test_flattened_inline_does_not_split_paragraph() {
    // sweeps the depths at which the cap lands right on the implicit paragraph
    let paragraph = Regex::new("(?s)^.*<p>x (<strong>z</strong>|z) y</p>.*$").unwrap();
    for depth in MAX_NESTING - 6..=MAX_NESTING + 6 {
        let mut handler = ToMarkdownContentHandler::new();
        handler.start_document().unwrap();
        for _ in 0..depth {
            start_element(&mut handler, "blockquote");
        }
        chars(&mut handler, "x ");
        start_element(&mut handler, "b");
        chars(&mut handler, "z");
        end_element(&mut handler, "b");
        chars(&mut handler, " y");
        for _ in 0..depth {
            end_element(&mut handler, "blockquote");
        }
        handler.end_document().unwrap();

        let html = render_html(handler.as_string());
        assert!(paragraph.is_match(&html).unwrap(), "depth {depth}: {html}");
    }
}

// Java: ToMarkdownContentHandlerTest#testInlineCode
#[test]
fn test_inline_code() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "p");
    chars(&mut handler, "Use the ");
    start_element(&mut handler, "code");
    chars(&mut handler, "println");
    end_element(&mut handler, "code");
    chars(&mut handler, " function.");
    end_element(&mut handler, "p");

    handler.end_document().unwrap();

    assert!(handler.as_string().contains("`println`"));
}

// Java: ToMarkdownContentHandlerTest#testBlockquote
#[test]
fn test_blockquote() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "blockquote");
    chars(&mut handler, "To be or not to be.");
    end_element(&mut handler, "blockquote");

    handler.end_document().unwrap();

    assert!(handler.as_string().contains("> To be or not to be."));
}

// Java: ToMarkdownContentHandlerTest#testHorizontalRule
#[test]
fn test_horizontal_rule() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "p");
    chars(&mut handler, "Above");
    end_element(&mut handler, "p");

    start_element(&mut handler, "hr");
    end_element(&mut handler, "hr");

    start_element(&mut handler, "p");
    chars(&mut handler, "Below");
    end_element(&mut handler, "p");

    handler.end_document().unwrap();

    let result = handler.as_string();
    assert!(result.contains("---"));
    assert!(result.contains("Above"));
    assert!(result.contains("Below"));
}

// Java: ToMarkdownContentHandlerTest#testLineBreak
#[test]
fn test_line_break() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "p");
    chars(&mut handler, "Line one");
    start_element(&mut handler, "br");
    end_element(&mut handler, "br");
    chars(&mut handler, "Line two");
    end_element(&mut handler, "p");

    handler.end_document().unwrap();

    // GFM hard line break: two trailing spaces before the newline
    assert!(handler.as_string().contains("Line one  \nLine two"));
}

// Java: ToMarkdownContentHandlerTest#testMathSpanWrittenVerbatim
#[test]
fn test_math_span_written_verbatim() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();
    start_element(&mut handler, "p");
    chars(&mut handler, "see u_0 and ");
    start_element_attr(&mut handler, "span", "class", "math inline");
    chars(&mut handler, "$u_0 \\in ");
    start_element(&mut handler, "span");
    chars(&mut handler, "\\mathcal{H} *");
    end_element(&mut handler, "span");
    chars(&mut handler, "\n x$");
    end_element(&mut handler, "span");
    end_element(&mut handler, "p");
    handler.end_document().unwrap();
    let md = handler.as_string();
    assert_contains("see u\\_0 and $`u_0 \\in \\mathcal{H} *  x`$", &md);
}

// Java: ToMarkdownContentHandlerTest#testMathSpanInTableCellEscapesPipes
#[test]
fn test_math_span_in_table_cell_escapes_pipes() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();
    script(
        &mut handler,
        &[
            "table", "tr", "th", "#h1", "/th", "th", "#h2", "/th", "/tr", "tr", "td",
        ],
    );
    start_element_attr(&mut handler, "span", "class", "math inline");
    chars(&mut handler, "$\\|x\\|_1$");
    end_element(&mut handler, "span");
    script(&mut handler, &["/td", "td", "#2", "/td", "/tr", "/table"]);
    handler.end_document().unwrap();
    assert_contains("|$`\\\\|x\\\\|_1`$|2|", handler.as_string());
}

// Java: ToMarkdownContentHandlerTest#testNonMathSpanStillEscaped
#[test]
fn test_non_math_span_still_escaped() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();
    start_element(&mut handler, "p");
    start_element_attr(&mut handler, "span", "class", "mathematics");
    chars(&mut handler, "u_0*");
    end_element(&mut handler, "span");
    end_element(&mut handler, "p");
    handler.end_document().unwrap();
    assert_contains("u\\_0\\*", handler.as_string());
}

// Java: ToMarkdownContentHandlerTest#testMathSpanCannotOpenHtmlOrLinks
#[test]
fn test_math_span_cannot_open_html_or_links() {
    let md = math_markdown(
        "$a<b <img src=x onerror=alert(1)><!-- c --> <http://x.example> [x](javascript:alert(1))$",
    );
    let html = render_html(&md);
    assert!(!html.contains("<img"), "{}", html);
    assert!(!html.contains("<!--"), "{}", html);
    assert!(!html.contains("href"), "{}", html);
    assert_contains("$`a<b <img", &md);
}

// Java: ToMarkdownContentHandlerTest#testBackticksCannotCloseMathCodeSpan
#[test]
fn test_backticks_cannot_close_math_code_span() {
    for tex in ["` <img src=x>", "a`b``c```d <img src=x>", "<img src=x> `"] {
        let html = render_html(math_markdown(&format!("${tex}$")));
        assert_contains(
            format!(
                "<code>{}</code>",
                tex.trim().replace('<', "&lt;").replace('>', "&gt;")
            ),
            &html,
        );
        assert!(!html.contains("<img"), "{}", html);
    }
}

// Java: ToMarkdownContentHandlerTest#testUndelimitedMathSpanIsEscaped
#[test]
fn test_undelimited_math_span_is_escaped() {
    let md = math_markdown_after("```u_0 \\", "<img src=x onerror=alert(1)>");
    assert_contains("u\\_0", &md);
    assert!(!render_html(&md).contains("<img"), "{}", md);
    assert!(!render_html(&md).contains("<pre>"), "{}", md);
}

/// Whatever text and math spans hold, the markdown renders to no element a
/// reader could act on: no raw HTML, comment, link or image.
// Java: ToMarkdownContentHandlerTest#testRandomMathSpansRenderNoHtmlOrLinks
#[test]
fn test_random_math_spans_render_no_html_or_links() {
    let pieces = [
        "<",
        ">",
        "[",
        "]",
        "(",
        ")",
        "!",
        ":",
        " ",
        "x",
        "img src=x",
        "javascript:alert(1)",
        "http://e.x",
        "\\",
        "$",
        "\\(",
        "\\)",
        "\\[",
        "\\]",
        "`",
        "```",
        "*",
        "&",
        "#",
        "-",
        "\"",
        "|",
        "<!--",
        "]:",
    ];
    let acted = Regex::new(
        "<(?!/?(p|code|em|strong|blockquote|ul|ol|li|pre|h[1-6])>|br ?/?>|hr ?/?>\
         |ol start=\"[0-9]+\">|pre><code class=\"language-)",
    )
    .unwrap();
    let mut r = Rng::new();
    let seed = r.0;
    for _ in 0..5000 {
        let mut handler = ToMarkdownContentHandler::new();
        handler.start_document().unwrap();
        start_element(&mut handler, "p");
        for _ in 0..1 + r.next_int(3) {
            let n = r.next_int(4);
            chars(&mut handler, random_pieces(&mut r, &pieces, n));
            start_element_attr(&mut handler, "span", "class", "math inline");
            let n = 1 + r.next_int(8);
            let tex = random_pieces(&mut r, &pieces, n);
            chars(
                &mut handler,
                if r.next_bool() {
                    format!("${tex}$")
                } else {
                    tex
                },
            );
            end_element(&mut handler, "span");
        }
        end_element(&mut handler, "p");
        handler.end_document().unwrap();
        let md = handler.as_string();
        let html = render_html(&md);
        assert!(
            !acted.is_match(&html).unwrap(),
            "seed={seed} md={md} html={html}"
        );
    }
}

// PDF custom structure types and Word style names become a single class token
// Java: ToMarkdownContentHandlerTest#testDocumentDerivedMathClassIsEscaped
#[test]
fn test_document_derived_math_class_is_escaped() {
    for cls in ["math", "math_inline", "math-display"] {
        let mut handler = ToMarkdownContentHandler::new();
        handler.start_document().unwrap();
        start_element(&mut handler, "p");
        start_element_attr(&mut handler, "span", "class", cls);
        chars(&mut handler, "$u_0$");
        end_element(&mut handler, "span");
        end_element(&mut handler, "p");
        handler.end_document().unwrap();
        assert_contains("u\\_0", handler.as_string());
    }
}

// Java: ToMarkdownContentHandlerTest#testEmphasisEdgeWhitespaceAndEmptyDropped
#[test]
fn test_emphasis_edge_whitespace_and_empty_dropped() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();
    start_element(&mut handler, "p");
    chars(&mut handler, "a");
    start_element(&mut handler, "b");
    chars(&mut handler, " Note: ");
    end_element(&mut handler, "b");
    chars(&mut handler, "b");
    start_element(&mut handler, "i");
    end_element(&mut handler, "i");
    start_element(&mut handler, "s");
    chars(&mut handler, " ");
    end_element(&mut handler, "s");
    chars(&mut handler, "c");
    start_element(&mut handler, "b");
    start_element(&mut handler, "i");
    chars(&mut handler, "x\u{00A0}");
    end_element(&mut handler, "i");
    end_element(&mut handler, "b");
    chars(&mut handler, "d");
    end_element(&mut handler, "p");
    handler.end_document().unwrap();
    assert_contains("a **Note:** b c**_x_**\u{00A0}d", handler.as_string());
}

// Java: ToMarkdownContentHandlerTest#testSupSubWrittenAsInlineHtml
#[test]
fn test_sup_sub_written_as_inline_html() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();
    start_element(&mut handler, "p");
    chars(&mut handler, "x");
    start_element(&mut handler, "sup");
    chars(&mut handler, "2*");
    end_element(&mut handler, "sup");
    chars(&mut handler, " H");
    start_element(&mut handler, "sub");
    start_element(&mut handler, "b");
    chars(&mut handler, "2");
    end_element(&mut handler, "b");
    end_element(&mut handler, "sub");
    chars(&mut handler, "O ");
    start_element(&mut handler, "code");
    chars(&mut handler, "a");
    start_element(&mut handler, "sup");
    chars(&mut handler, "b");
    end_element(&mut handler, "sup");
    end_element(&mut handler, "code");
    end_element(&mut handler, "p");
    handler.end_document().unwrap();
    assert_contains(
        "x<sup>2\\*</sup> H<sub>**2**</sub>O `ab`",
        handler.as_string(),
    );
}

// Java: ToMarkdownContentHandlerTest#testEmptyAndBlankSupSubDropped
#[test]
fn test_empty_and_blank_sup_sub_dropped() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();
    start_element(&mut handler, "p");
    chars(&mut handler, "a");
    start_element(&mut handler, "sup");
    end_element(&mut handler, "sup");
    chars(&mut handler, "b");
    start_element(&mut handler, "sub");
    chars(&mut handler, " ");
    end_element(&mut handler, "sub");
    chars(&mut handler, "c");
    start_element(&mut handler, "sup");
    start_element(&mut handler, "sub");
    end_element(&mut handler, "sub");
    end_element(&mut handler, "sup");
    chars(&mut handler, "d");
    end_element(&mut handler, "p");
    handler.end_document().unwrap();
    let md = handler.as_string();
    assert!(!md.contains("sup>") || md.contains("sub>"), "{}", md);
    assert_contains("ab c", &md);
}

// Java: ToMarkdownContentHandlerTest#testSupAcrossBlockDropsTags
#[test]
fn test_sup_across_block_drops_tags() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();
    start_element(&mut handler, "sup");
    chars(&mut handler, "a");
    start_element(&mut handler, "p");
    chars(&mut handler, "b");
    end_element(&mut handler, "p");
    end_element(&mut handler, "sup");
    handler.end_document().unwrap();
    let md = handler.as_string();
    assert!(!md.contains("sup>"), "{}", md);
    assert_contains("a", &md);
    assert_contains("b", &md);
}

// Java: ToMarkdownContentHandlerTest#testTextAfterMathSpanKeepsLeadingSpace
#[test]
fn test_text_after_math_span_keeps_leading_space() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();
    start_element(&mut handler, "p");
    start_element_attr(&mut handler, "span", "class", "math inline");
    chars(&mut handler, "$x$");
    end_element(&mut handler, "span");
    chars(&mut handler, " is small");
    end_element(&mut handler, "p");
    handler.end_document().unwrap();
    assert_contains("$`x`$ is small", handler.as_string());
}

// Java: ToMarkdownContentHandlerTest#testBoldInsideListItem
#[test]
fn test_bold_inside_list_item() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "ul");
    start_element(&mut handler, "li");
    start_element(&mut handler, "b");
    chars(&mut handler, "Important");
    end_element(&mut handler, "b");
    chars(&mut handler, " item");
    end_element(&mut handler, "li");
    end_element(&mut handler, "ul");

    handler.end_document().unwrap();

    assert!(handler.as_string().contains("- **Important** item"));
}

// Java: ToMarkdownContentHandlerTest#testLinkInsideHeading
#[test]
fn test_link_inside_heading() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "h2");
    start_element_attr(&mut handler, "a", "href", "https://example.com");
    chars(&mut handler, "Linked Title");
    end_element(&mut handler, "a");
    end_element(&mut handler, "h2");

    handler.end_document().unwrap();

    assert!(
        handler
            .as_string()
            .contains("## [Linked Title](https://example.com)")
    );
}

// Java: ToMarkdownContentHandlerTest#testScriptContentSkipped
#[test]
fn test_script_content_skipped() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "p");
    chars(&mut handler, "Before");
    end_element(&mut handler, "p");

    start_element(&mut handler, "script");
    chars(&mut handler, "alert('xss');");
    end_element(&mut handler, "script");

    start_element(&mut handler, "p");
    chars(&mut handler, "After");
    end_element(&mut handler, "p");

    handler.end_document().unwrap();

    let result = handler.as_string();
    assert!(result.contains("Before"));
    assert!(result.contains("After"));
    assert!(!result.contains("alert"));
}

// Java: ToMarkdownContentHandlerTest#testStyleContentSkipped
#[test]
fn test_style_content_skipped() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "p");
    chars(&mut handler, "Visible");
    end_element(&mut handler, "p");

    start_element(&mut handler, "style");
    chars(&mut handler, "body { color: red; }");
    end_element(&mut handler, "style");

    handler.end_document().unwrap();

    let result = handler.as_string();
    assert!(result.contains("Visible"));
    assert!(!result.contains("color"));
}

// Java: ToMarkdownContentHandlerTest#testMarkdownEscaping
#[test]
fn test_markdown_escaping() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "p");
    chars(&mut handler, "Special chars: * _ [ ] # | \\ `");
    end_element(&mut handler, "p");

    handler.end_document().unwrap();

    let result = handler.as_string();
    assert!(result.contains("\\*"));
    assert!(result.contains("\\_"));
    assert!(result.contains("\\["));
    assert!(result.contains("\\]"));
    // '#' only needs escaping at line start, so it is left bare mid-line
    assert!(result.contains("#"));
    assert!(!result.contains("\\#"));
    assert!(result.contains("\\|"));
    assert!(result.contains("\\\\"));
    assert!(result.contains("\\`"));
}

// Java: ToMarkdownContentHandlerTest#testNoEscapingInCodeBlock
#[test]
fn test_no_escaping_in_code_block() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "pre");
    start_element(&mut handler, "code");
    chars(&mut handler, "x * y = z");
    end_element(&mut handler, "code");
    end_element(&mut handler, "pre");

    handler.end_document().unwrap();

    let result = handler.as_string();
    // Inside code blocks, * should NOT be escaped
    assert!(result.contains("x * y = z"));
    assert!(!result.contains("\\*"));
}

// Java: ToMarkdownContentHandlerTest#testNoEscapingInInlineCode
#[test]
fn test_no_escaping_in_inline_code() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "p");
    start_element(&mut handler, "code");
    chars(&mut handler, "a*b");
    end_element(&mut handler, "code");
    end_element(&mut handler, "p");

    handler.end_document().unwrap();

    let result = handler.as_string();
    assert!(result.contains("`a*b`"));
}

// Java: ToMarkdownContentHandlerTest#testDefinitionList
#[test]
fn test_definition_list() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "dl");
    start_element(&mut handler, "dt");
    chars(&mut handler, "Term");
    end_element(&mut handler, "dt");
    start_element(&mut handler, "dd");
    chars(&mut handler, "Definition of the term");
    end_element(&mut handler, "dd");
    end_element(&mut handler, "dl");

    handler.end_document().unwrap();

    let result = handler.as_string();
    assert!(result.contains("**Term**"));
    assert!(result.contains(": Definition of the term"));
}

// Java: ToMarkdownContentHandlerTest#testDiv
#[test]
fn test_div() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "div");
    chars(&mut handler, "Content in div");
    end_element(&mut handler, "div");

    start_element(&mut handler, "div");
    chars(&mut handler, "Another div");
    end_element(&mut handler, "div");

    handler.end_document().unwrap();

    let result = handler.as_string();
    assert!(result.contains("Content in div"));
    assert!(result.contains("Another div"));
    // Divs should be separated
    assert!(result.contains("Content in div\n\nAnother div"));
}

// Java: ToMarkdownContentHandlerTest#testNoExcessiveBlankLines
#[test]
fn test_no_excessive_blank_lines() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    // Simulate SAX events with whitespace text nodes between elements,
    // as typically produced by XHTML parsers
    start_element(&mut handler, "div");
    chars(&mut handler, "\n  ");
    start_element(&mut handler, "p");
    chars(&mut handler, "First");
    end_element(&mut handler, "p");
    chars(&mut handler, "\n  ");
    end_element(&mut handler, "div");

    chars(&mut handler, "\n  ");

    start_element(&mut handler, "div");
    chars(&mut handler, "\n  ");
    end_element(&mut handler, "div");

    chars(&mut handler, "\n  ");

    start_element(&mut handler, "div");
    chars(&mut handler, "\n  ");
    start_element(&mut handler, "p");
    chars(&mut handler, "Second");
    end_element(&mut handler, "p");
    chars(&mut handler, "\n  ");
    end_element(&mut handler, "div");

    handler.end_document().unwrap();

    let result = handler.as_string();
    // Should not have more than one blank line (two consecutive newlines) anywhere
    assert!(
        !result.contains("\n\n\n"),
        "Output should not contain triple newlines: {result}"
    );
    assert_contains("First", &result);
    assert_contains("Second", &result);
}

// Java: ToMarkdownContentHandlerTest#testInlineSpacesPreserved
#[test]
fn test_inline_spaces_preserved() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "p");
    start_element(&mut handler, "b");
    chars(&mut handler, "bold");
    end_element(&mut handler, "b");
    chars(&mut handler, " ");
    start_element(&mut handler, "i");
    chars(&mut handler, "italic");
    end_element(&mut handler, "i");
    end_element(&mut handler, "p");

    handler.end_document().unwrap();

    let result = handler.as_string();
    // Space between bold and italic should be preserved
    assert!(result.contains("**bold** *italic*"));
}

// Java: ToMarkdownContentHandlerTest#testLinkTextEscaped
#[test]
fn test_link_text_escaped() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "p");
    start_element_attr(&mut handler, "a", "href", "https://good.example");
    chars(&mut handler, "x](https://evil.example)");
    end_element(&mut handler, "a");
    end_element(&mut handler, "p");

    handler.end_document().unwrap();

    let result = handler.as_string();
    // the ] in the link text must be escaped so it cannot close the link early
    assert!(result.contains("x\\]"), "{}", result);
    assert!(!result.contains("[x](https://evil.example)"), "{}", result);
}

// Java: ToMarkdownContentHandlerTest#testLinkHrefNoBreakout
#[test]
fn test_link_href_no_breakout() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "p");
    start_element_attr(&mut handler, "a", "href", "https://evil.example) text");
    chars(&mut handler, "click");
    end_element(&mut handler, "a");
    end_element(&mut handler, "p");

    handler.end_document().unwrap();

    let result = handler.as_string();
    // a destination with spaces/parens must be wrapped so it cannot terminate (..) early
    assert!(result.contains("](<https://evil.example"), "{}", result);
    assert!(!result.contains("](https://evil.example)"), "{}", result);
}

// Java: ToMarkdownContentHandlerTest#testImageAltAndSrcEscaped
#[test]
fn test_image_alt_and_src_escaped() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "p");
    let mut atts = Attributes::new();
    atts.add_attribute("", "alt", "alt", "CDATA", "a]b");
    atts.add_attribute("", "src", "src", "CDATA", "https://evil.example) x");
    start_element_atts(&mut handler, "img", &atts);
    end_element(&mut handler, "img");
    end_element(&mut handler, "p");

    handler.end_document().unwrap();

    let result = handler.as_string();
    assert!(result.contains("a\\]b"), "{}", result);
    assert!(result.contains("](<https://evil.example"), "{}", result);
    assert!(!result.contains("](https://evil.example)"), "{}", result);
}

// Java: ToMarkdownContentHandlerTest#testTableCellPipeEscaped
#[test]
fn test_table_cell_pipe_escaped() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "table");
    start_element(&mut handler, "tr");
    start_element(&mut handler, "td");
    chars(&mut handler, "a|b");
    end_element(&mut handler, "td");
    start_element(&mut handler, "td");
    chars(&mut handler, "c");
    end_element(&mut handler, "td");
    end_element(&mut handler, "tr");
    end_element(&mut handler, "table");

    handler.end_document().unwrap();

    let result = handler.as_string();
    // a pipe inside a cell must be escaped so it does not inject an extra column
    assert!(result.contains("|a\\|b|c|"), "{}", result);
}

// Java: ToMarkdownContentHandlerTest#testTableCellNewlineFolded
#[test]
fn test_table_cell_newline_folded() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "table");
    start_element(&mut handler, "tr");
    start_element(&mut handler, "td");
    chars(&mut handler, "a\nb");
    end_element(&mut handler, "td");
    end_element(&mut handler, "tr");
    end_element(&mut handler, "table");

    handler.end_document().unwrap();

    let result = handler.as_string();
    // a newline inside a cell must not terminate the table row
    assert!(result.contains("|a b|"), "{}", result);
}

// Java: ToMarkdownContentHandlerTest#testTableCellLineBreak
#[test]
fn test_table_cell_line_break() {
    // the shape a VLM table with multi-line cells arrives in
    let result = render_no_throw("br in cells", |h| {
        script(
            h,
            &[
                "table",
                "tr",
                "th",
                "#Nandina",
                "br",
                "/br",
                "#\n(berrying varieties)",
                "/th",
                "th",
                "#Name",
                "/th",
                "/tr",
                "tr",
                "td",
                "#Bush Germander,",
                "br",
                "/br",
                "# ",
                "#Barbados Cherry",
                "/td",
                "td",
                "#x",
                "/td",
                "/tr",
                "/table",
            ],
        )
    });
    assert!(
        result.contains("|Nandina<br>(berrying varieties)|Name|\n"),
        "{}",
        result
    );
    assert!(
        result.contains("|Bush Germander,<br>Barbados Cherry|x|\n"),
        "{}",
        result
    );
    assert!(!result.contains("&#32;"), "{}", result);
}

// Java: ToMarkdownContentHandlerTest#testMergedCellsWriteHtmlTable
#[test]
fn test_merged_cells_write_html_table() {
    let result = render_no_throw("colspan", |h| {
        script(
            h,
            &[
                "p",
                "#before",
                "/p",
                "table",
                "thead",
                "tr",
                "th colspan=2",
                "#Region",
                "/th",
                "/tr",
                "/thead",
                "tbody",
                "tr",
                "td rowspan=2",
                "#North",
                "/td",
                "td",
                "#1 < 2 & *x*",
                "/td",
                "/tr",
                "tr",
                "td colspan=1",
                "#Q",
                "b",
                "#2",
                "/b",
                "/td",
                "/tr",
                "/tbody",
                "/table",
                "p",
                "#after",
                "/p",
            ],
        )
    });
    assert_eq!(
        "before\n\n\
         <table><thead><tr><th colspan=\"2\">Region</th></tr>\n</thead>\n\
         <tbody><tr><td rowspan=\"2\">North</td><td>1 &lt; 2 &amp; *x*</td></tr>\n\
         <tr><td>Q<b>2</b></td></tr>\n</tbody>\n</table>\n\n\
         after\n",
        result
    );
}

// Java: ToMarkdownContentHandlerTest#testNestedTableRowsAndCellsSeparated
#[test]
fn test_nested_table_rows_and_cells_separated() {
    let result = render_no_throw("nested", |h| {
        script(
            h,
            &[
                "table", "tr", "th", "#outer", "/th", "/tr", "tr", "td", "table", "tr", "td", "#a",
                "/td", "td", "#b", "/td", "/tr", "tr", "td", "#c", "/td", "/tr", "/table", "#tail",
                "/td", "/tr", "/table", "p", "#after", "/p",
            ],
        )
    });
    assert!(!result.contains("<table"), "{}", result);
    assert_contains("|a b<br>c<br>tail|", &result);
}

// Java: ToMarkdownContentHandlerTest#testNestedTableInMergedCellTableKeptInHtml
#[test]
fn test_nested_table_in_merged_cell_table_kept_in_html() {
    let result = render_no_throw("nested in spans", |h| {
        script(
            h,
            &[
                "table",
                "tr",
                "td colspan=2",
                "table",
                "tr",
                "td",
                "#inner",
                "/td",
                "/tr",
                "/table",
                "/td",
                "/tr",
                "/table",
            ],
        )
    });
    assert_contains(
        "<td colspan=\"2\"><table><tr><td>inner</td></tr></table></td>",
        &result,
    );
}

// Java: ToMarkdownContentHandlerTest#testHtmlTableHasNoBlankLine
#[test]
fn test_html_table_has_no_blank_line() {
    // a CommonMark HTML block ends at the first blank line
    let result = render_no_throw("blank lines", |h| {
        script(
            h,
            &[
                "table",
                "tr",
                "td colspan=2",
                "#a\n\n\nb",
                "/td",
                "/tr",
                "tr",
                "td",
                "pre",
                "#x\n\ny",
                "/pre",
                "/td",
                "td",
                "p",
                "#one",
                "/p",
                "p",
                "#two",
                "/p",
                "/td",
                "/tr",
                "/table",
            ],
        )
    });
    let table = &result[..result.find("</table>").unwrap()];
    assert!(!table.contains("\n\n"), "{}", result);
    assert_contains("<td colspan=\"2\">a b</td>", &result);
    assert_contains("<pre>x&#10;&#10;y</pre>", &result);
    assert_contains("<td><p>one</p><p>two</p></td>", &result);
}

// Java: ToMarkdownContentHandlerTest#testPlainTableStaysPipeTable
#[test]
fn test_plain_table_stays_pipe_table() {
    let result = render_no_throw("plain", |h| {
        script(
            h,
            &[
                "table",
                "tr",
                "th colspan=1",
                "#a",
                "/th",
                "th",
                "#b",
                "/th",
                "/tr",
                "tr",
                "td",
                "p",
                "#one",
                "/p",
                "p",
                "#two",
                "/p",
                "/td",
                "td",
                "#2",
                "/td",
                "/tr",
                "/table",
            ],
        )
    });
    assert!(!result.contains("<table"), "{}", result);
    assert_contains("|a|b|", &result);
}

// Java: ToMarkdownContentHandlerTest#testHtmlTableInListItem
#[test]
fn test_html_table_in_list_item() {
    let result = render_no_throw("in list", |h| {
        script(
            h,
            &[
                "ul",
                "li",
                "#item",
                "table",
                "tr",
                "td colspan=2",
                "#x",
                "/td",
                "/tr",
                "/table",
                "/li",
                "/ul",
                "p",
                "#after",
                "/p",
            ],
        )
    });
    assert_contains("<td colspan=\"2\">x</td>", &result);
    assert_contains("after", &result);
}

// Java: ToMarkdownContentHandlerTest#testNoEscapedSpaceAtLineStart
#[test]
fn test_no_escaped_space_at_line_start() {
    let result = render_no_throw("whitespace after br", |h| {
        script(
            h,
            &[
                "p", "#Com mon", "br", "/br", "#\n Nam", "/p", "p", "#one", "br", "/br", "# ",
                "#two", "/p", "p", "# ", "# lead", "/p",
            ],
        )
    });
    assert!(result.contains("Com mon  \nNam"), "{}", result);
    assert!(result.contains("one  \ntwo"), "{}", result);
    assert!(result.contains("\nlead"), "{}", result);
    assert!(!result.contains("&#32;"), "{}", result);
}

// Java: ToMarkdownContentHandlerTest#testHandlerTypeParsingMarkdown
#[test]
fn test_handler_type_parsing_markdown() {
    for name in ["markdown", "md", "MARKDOWN", "MD"] {
        assert_eq!(
            Some(HandlerType::Markdown),
            BasicContentHandlerFactory::parse_handler_type(Some(name), Some(HandlerType::Text))
        );
    }
}

// Java: ToMarkdownContentHandlerTest#testFactoryCreatesMarkdownHandler (the
// `instanceof` check becomes the handler's Markdown output)
#[test]
fn test_factory_creates_markdown_handler() {
    let factory = BasicContentHandlerFactory::new(HandlerType::Markdown, -1);
    let mut handler = factory.create_handler(None);
    start_element(&mut handler, "h1");
    chars(&mut handler, "T");
    end_element(&mut handler, "h1");
    handler.end_document().unwrap();
    assert_eq!("# T\n", handler.as_string());
}

// Java: ToMarkdownContentHandlerTest#testTableWithOnlyTd
#[test]
fn test_table_with_only_td() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "table");

    start_element(&mut handler, "tr");
    start_element(&mut handler, "td");
    chars(&mut handler, "A");
    end_element(&mut handler, "td");
    start_element(&mut handler, "td");
    chars(&mut handler, "B");
    end_element(&mut handler, "td");
    end_element(&mut handler, "tr");

    start_element(&mut handler, "tr");
    start_element(&mut handler, "td");
    chars(&mut handler, "C");
    end_element(&mut handler, "td");
    start_element(&mut handler, "td");
    chars(&mut handler, "D");
    end_element(&mut handler, "td");
    end_element(&mut handler, "tr");

    end_element(&mut handler, "table");

    handler.end_document().unwrap();

    let result = handler.as_string();
    assert!(result.contains("|A|B|"));
    assert!(result.contains("|---|---|"));
    assert!(result.contains("|C|D|"));
}

// Java: ToMarkdownContentHandlerTest#testNestedTableSeparatedInCell
#[test]
fn test_nested_table_separated_in_cell() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();

    start_element(&mut handler, "table");

    // Outer header row
    start_element(&mut handler, "tr");
    start_element(&mut handler, "th");
    chars(&mut handler, "Outer1");
    end_element(&mut handler, "th");
    start_element(&mut handler, "th");
    chars(&mut handler, "Outer2");
    end_element(&mut handler, "th");
    end_element(&mut handler, "tr");

    // Outer data row with nested table in second cell
    start_element(&mut handler, "tr");
    start_element(&mut handler, "td");
    chars(&mut handler, "A");
    end_element(&mut handler, "td");
    start_element(&mut handler, "td");
    chars(&mut handler, "B");

    start_element(&mut handler, "table");
    start_element(&mut handler, "tr");
    start_element(&mut handler, "td");
    chars(&mut handler, "Inner");
    end_element(&mut handler, "td");
    end_element(&mut handler, "tr");
    end_element(&mut handler, "table");

    end_element(&mut handler, "td");
    end_element(&mut handler, "tr");

    end_element(&mut handler, "table");

    handler.end_document().unwrap();

    let result = handler.as_string();
    assert!(result.contains("|Outer1|Outer2|"), "{}", result);
    // the nested table's text is kept apart from the cell's ("BInner" before)
    assert!(result.contains("|A|B<br>Inner|"), "{}", result);
    assert!(!result.contains("<table"), "{}", result);
}

const ALL_ELEMENTS: &[&str] = &[
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "p",
    "div",
    "span",
    "b",
    "strong",
    "i",
    "em",
    "a",
    "img",
    "ul",
    "ol",
    "li",
    "table",
    "tr",
    "th",
    "td",
    "blockquote",
    "pre",
    "code",
    "br",
    "hr",
    "dl",
    "dt",
    "dd",
    "script",
    "style",
    "html",
    "head",
    "body",
    "title",
    "meta",
];

/// Random sequences of start/end/character events with no guarantee of
/// proper nesting: the handler must not fail.
// Java: ToMarkdownContentHandlerTest#testRandomUnbalancedTags (@RepeatedTest(100))
#[test]
fn test_random_unbalanced_tags() {
    let mut rng = Rng::new();
    for _ in 0..100 {
        let mut handler = ToMarkdownContentHandler::new();
        handler.start_document().unwrap();
        let num_events = 50 + rng.next_int(150);
        for _ in 0..num_events {
            let action = rng.next_int(4);
            let elem = ALL_ELEMENTS[rng.next_int(ALL_ELEMENTS.len())];
            match action {
                0 => {
                    // start element (possibly with attributes)
                    if elem == "a" {
                        start_element_attr(&mut handler, elem, "href", random_text(&mut rng));
                    } else if elem == "img" {
                        let mut atts = Attributes::new();
                        atts.add_attribute("", "src", "src", "CDATA", &random_text(&mut rng));
                        atts.add_attribute("", "alt", "alt", "CDATA", &random_text(&mut rng));
                        start_element_atts(&mut handler, elem, &atts);
                    } else {
                        start_element(&mut handler, elem);
                    }
                }
                // end element (possibly unmatched)
                1 => end_element(&mut handler, elem),
                // characters: control characters, nulls and non-characters
                // included (no SafeContentHandler upstream)
                2 => chars(&mut handler, random_text(&mut rng)),
                _ => handler.ignorable_whitespace("  \t\n").unwrap(),
            }
        }
        handler.end_document().unwrap();
        let _ = handler.as_string();
    }
}

/**
 * Test extra endElement calls with no matching start -- should not throw.
 */
// Java: ToMarkdownContentHandlerTest#testExtraEndElements
#[test]
fn test_extra_end_elements() {
    let mut handler = ToMarkdownContentHandler::new();

    {
        handler.start_document().unwrap();

        // End elements with no matching starts
        end_element(&mut handler, "p");
        end_element(&mut handler, "table");
        end_element(&mut handler, "tr");
        end_element(&mut handler, "td");
        end_element(&mut handler, "ul");
        end_element(&mut handler, "li");
        end_element(&mut handler, "a");
        end_element(&mut handler, "pre");
        end_element(&mut handler, "code");
        end_element(&mut handler, "blockquote");
        end_element(&mut handler, "b");
        end_element(&mut handler, "i");
        end_element(&mut handler, "script");
        end_element(&mut handler, "style");

        handler.end_document().unwrap();
    }
}

/**
 * Test start elements with no matching end -- should not throw.
 */
// Java: ToMarkdownContentHandlerTest#testUnclosedElements
#[test]
fn test_unclosed_elements() {
    let mut handler = ToMarkdownContentHandler::new();

    {
        handler.start_document().unwrap();

        start_element(&mut handler, "p");
        chars(&mut handler, "unclosed paragraph");
        start_element(&mut handler, "b");
        chars(&mut handler, "unclosed bold");
        start_element_attr(&mut handler, "a", "href", "http://example.com");
        chars(&mut handler, "unclosed link");
        start_element(&mut handler, "ul");
        start_element(&mut handler, "li");
        chars(&mut handler, "unclosed list item");
        start_element(&mut handler, "table");
        start_element(&mut handler, "tr");
        start_element(&mut handler, "td");
        chars(&mut handler, "unclosed cell");
        start_element(&mut handler, "blockquote");
        chars(&mut handler, "unclosed quote");
        start_element(&mut handler, "pre");
        chars(&mut handler, "unclosed pre");

        handler.end_document().unwrap();
    }
}

// Java: ToMarkdownContentHandlerTest#testMisnestedBlockInsideInlineAndCrossedClose
#[test]
fn test_misnested_block_inside_inline_and_crossed_close() {
    // Classic broken nesting a misbehaving parser can emit: a block opened
    // inside an inline, with crossed end tags (<p><div></p></div>). The AST
    // builder must not throw (commonmark rejects a block under an inline) and
    // must still render the text.
    let mut handler = ToMarkdownContentHandler::new();
    let result = {
        handler.start_document().unwrap();
        start_element(&mut handler, "p");
        start_element(&mut handler, "div");
        chars(&mut handler, "misnested text");
        end_element(&mut handler, "p");
        end_element(&mut handler, "div");
        handler.end_document().unwrap();
        handler.as_string()
    };
    assert_contains("misnested text", &result);
}

// Java: ToMarkdownContentHandlerTest#testInlineSpanningBlockBoundaries
#[test]
fn test_inline_spanning_block_boundaries() {
    // <b>bold<p>para</b>more</p>: inline opened, a block opened inside it, the
    // inline closed across the block boundary, then more text. Must not throw
    // and must preserve all the text.
    let mut handler = ToMarkdownContentHandler::new();
    let result = {
        handler.start_document().unwrap();
        start_element(&mut handler, "b");
        chars(&mut handler, "bold");
        start_element(&mut handler, "p");
        chars(&mut handler, "para");
        end_element(&mut handler, "b");
        chars(&mut handler, "more");
        end_element(&mut handler, "p");
        handler.end_document().unwrap();
        handler.as_string()
    };
    assert_contains("bold", &result);
    assert_contains("para", &result);
    assert_contains("more", &result);
}

// Java: ToMarkdownContentHandlerTest#testContentPreservedWhenParserThrowsBeforeEndDocument
#[test]
fn test_content_preserved_when_parser_throws_before_end_document() {
    // A parser that writes content and then throws never calls endDocument().
    // Because this handler builds an AST and renders at endDocument, partial
    // content would be lost if toString() relied solely on a completed render.
    // It must instead render what has been received so far -- matching the
    // streaming writer this replaced. (Regression guard for the rmeta NPE case.)
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();
    start_element(&mut handler, "p");
    chars(&mut handler, "some content");
    end_element(&mut handler, "p");
    // deliberately NO endDocument() -- simulates a parser exception mid-document
    assert_contains("some content", handler.as_string());
}

// Java: ToMarkdownContentHandlerTest#testPartialContentWithStillOpenElementsNoEndDocument
#[test]
fn test_partial_content_with_still_open_elements_no_end_document() {
    // Same failure mode, but the exception lands while elements are still open
    // (no end tags, no endDocument). Content received so far must still surface.
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();
    start_element(&mut handler, "h1");
    chars(&mut handler, "Heading");
    start_element(&mut handler, "p");
    chars(&mut handler, "body text");
    // no end tags, no endDocument()
    let result = handler.as_string();
    assert_contains("Heading", &result);
    assert_contains("body text", &result);
}

/**
 * Test deeply nested elements of the same type -- should not throw.
 */
// Java: ToMarkdownContentHandlerTest#testDeeplyNestedSameElement
#[test]
fn test_deeply_nested_same_element() {
    let mut handler = ToMarkdownContentHandler::new();

    {
        handler.start_document().unwrap();

        // Deeply nested lists
        for i in 0..50 {
            start_element(&mut handler, "ul");
            start_element(&mut handler, "li");
            chars(&mut handler, format!("level {i}"));
        }
        for _ in 0..50 {
            end_element(&mut handler, "li");
            end_element(&mut handler, "ul");
        }

        // Deeply nested blockquotes
        for _ in 0..20 {
            start_element(&mut handler, "blockquote");
        }
        chars(&mut handler, "deep quote");
        for _ in 0..20 {
            end_element(&mut handler, "blockquote");
        }

        handler.end_document().unwrap();
    }
}

/**
 * Test interleaved (improperly nested) elements -- should not throw.
 */
// Java: ToMarkdownContentHandlerTest#testInterleavedElements
#[test]
fn test_interleaved_elements() {
    let mut handler = ToMarkdownContentHandler::new();

    {
        handler.start_document().unwrap();

        // <b><i>text</b></i> -- improper nesting
        start_element(&mut handler, "b");
        start_element(&mut handler, "i");
        chars(&mut handler, "interleaved");
        end_element(&mut handler, "b");
        end_element(&mut handler, "i");

        // <table><p>text</table></p>
        start_element(&mut handler, "table");
        start_element(&mut handler, "p");
        chars(&mut handler, "table with p");
        end_element(&mut handler, "table");
        end_element(&mut handler, "p");

        // <ul><h1>text</ul></h1>
        start_element(&mut handler, "ul");
        start_element(&mut handler, "h1");
        chars(&mut handler, "list with heading");
        end_element(&mut handler, "ul");
        end_element(&mut handler, "h1");

        handler.end_document().unwrap();
    }
}

// --- untrusted content cannot break out of inline/table structure ---

// Java: ToMarkdownContentHandlerTest#testLinkTextCannotBreakOut
#[test]
fn test_link_text_cannot_break_out() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();
    start_element(&mut handler, "p");
    start_element_attr(&mut handler, "a", "href", "https://good.example");
    chars(&mut handler, "x](https://evil.example)");
    end_element(&mut handler, "a");
    end_element(&mut handler, "p");
    handler.end_document().unwrap();

    let result = handler.as_string();
    // the ] in the link text is escaped, so it cannot close the link early
    assert!(result.contains("x\\]"), "{}", result);
    assert!(!result.contains("x](https://evil.example)"), "{}", result);
    assert!(result.contains("](https://good.example)"), "{}", result);
}

// Java: ToMarkdownContentHandlerTest#testLinkDestinationWithSpaceAndParenWrapped
#[test]
fn test_link_destination_with_space_and_paren_wrapped() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();
    start_element(&mut handler, "p");
    start_element_attr(&mut handler, "a", "href", "https://evil.example) text");
    chars(&mut handler, "click");
    end_element(&mut handler, "a");
    end_element(&mut handler, "p");
    handler.end_document().unwrap();

    let result = handler.as_string();
    // a destination with spaces/parens is wrapped in <> so it cannot terminate early
    assert!(
        result.contains("](<https://evil.example) text>)"),
        "{}",
        result
    );
}

// Java: ToMarkdownContentHandlerTest#testTableCellPipeAndNewlineContained
#[test]
fn test_table_cell_pipe_and_newline_contained() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();
    start_element(&mut handler, "table");
    start_element(&mut handler, "tr");
    start_element(&mut handler, "th");
    chars(&mut handler, "h1");
    end_element(&mut handler, "th");
    start_element(&mut handler, "th");
    chars(&mut handler, "h2");
    end_element(&mut handler, "th");
    end_element(&mut handler, "tr");
    start_element(&mut handler, "tr");
    start_element(&mut handler, "td");
    chars(&mut handler, "a|b\nc");
    end_element(&mut handler, "td");
    start_element(&mut handler, "td");
    chars(&mut handler, "d");
    end_element(&mut handler, "td");
    end_element(&mut handler, "tr");
    end_element(&mut handler, "table");
    handler.end_document().unwrap();

    let result = handler.as_string();
    // pipe escaped, newline folded: cell stays one cell, row stays two columns
    assert!(result.contains("|a\\|b c|d|"), "{}", result);
}

// Java: ToMarkdownContentHandlerTest#testImageAltAndSrcCannotBreakOut
#[test]
fn test_image_alt_and_src_cannot_break_out() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();
    start_element(&mut handler, "p");
    let mut atts = Attributes::new();
    atts.add_attribute("", "alt", "alt", "CDATA", "a]b");
    atts.add_attribute("", "src", "src", "CDATA", "https://evil.example) x");
    start_element_atts(&mut handler, "img", &atts);
    end_element(&mut handler, "img");
    end_element(&mut handler, "p");
    handler.end_document().unwrap();

    let result = handler.as_string();
    assert!(result.contains("a\\]b"), "{}", result);
    assert!(!result.contains("](https://evil.example) x)"), "{}", result);
}

// Java: ToMarkdownContentHandlerTest#testLineBreakInCodeSpanCannotOpenHtml
#[test]
fn test_line_break_in_code_span_cannot_open_html() {
    for line_break in ["\n", "\r", "\r\n"] {
        let mut handler = ToMarkdownContentHandler::new();
        handler.start_document().unwrap();
        start_element(&mut handler, "p");
        chars(&mut handler, "See ");
        start_element(&mut handler, "code");
        chars(
            &mut handler,
            format!("x{line_break}<details open ontoggle=alert(1)>"),
        );
        end_element(&mut handler, "code");
        chars(&mut handler, " here");
        end_element(&mut handler, "p");
        handler.end_document().unwrap();

        let md = handler.as_string();
        let html = render_html(&md);
        assert!(!html.contains("<details"), "{}", md);
        assert_contains("&lt;details open ontoggle=alert(1)&gt;</code> here", &html);
    }
}

// Java: ToMarkdownContentHandlerTest#testCarriageReturnInCodeBlockCannotLeaveContainer
#[test]
fn test_carriage_return_in_code_block_cannot_leave_container() {
    for container in ["li", "blockquote"] {
        for line_break in ["\r", "\r\n"] {
            let mut handler = ToMarkdownContentHandler::new();
            handler.start_document().unwrap();
            if container == "li" {
                start_element(&mut handler, "ul");
            }
            start_element(&mut handler, container);
            start_element(&mut handler, "pre");
            chars(
                &mut handler,
                format!("a{line_break}<img src=x onerror=alert(1)>"),
            );
            end_element(&mut handler, "pre");
            end_element(&mut handler, container);
            if container == "li" {
                end_element(&mut handler, "ul");
            }
            handler.end_document().unwrap();

            let md = handler.as_string();
            let html = render_html(&md);
            assert!(!html.contains("<img"), "{}", md);
            assert_contains(
                "<pre><code>a\n&lt;img src=x onerror=alert(1)&gt;\n</code></pre>",
                &html,
            );
        }
    }
}

// Java: ToMarkdownContentHandlerTest#testLineBreakInImageAltOrDestinationStaysInline
#[test]
fn test_line_break_in_image_alt_or_destination_stays_inline() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();
    start_element(&mut handler, "p");
    let mut atts = Attributes::new();
    atts.add_attribute("", "alt", "alt", "CDATA", "a\r# alt");
    atts.add_attribute("", "src", "src", "CDATA", "i.png\r# src");
    start_element_atts(&mut handler, "img", &atts);
    end_element(&mut handler, "img");
    start_element_attr(&mut handler, "a", "href", "http://e\r#href");
    chars(&mut handler, "link");
    end_element(&mut handler, "a");
    end_element(&mut handler, "p");
    handler.end_document().unwrap();

    let md = handler.as_string();
    let html = render_html(&md);
    assert!(!html.contains("<h1>"), "{}", md);
    assert_contains("alt=\"a # alt\"", &html);
    assert_contains(">link</a>", &html);
}

// Java: ToMarkdownContentHandlerTest#testBoldInsideLinkIsNested
#[test]
fn test_bold_inside_link_is_nested() {
    let mut handler = ToMarkdownContentHandler::new();
    handler.start_document().unwrap();
    start_element(&mut handler, "p");
    start_element_attr(&mut handler, "a", "href", "https://example.com");
    start_element(&mut handler, "b");
    chars(&mut handler, "bold link");
    end_element(&mut handler, "b");
    end_element(&mut handler, "a");
    end_element(&mut handler, "p");
    handler.end_document().unwrap();

    let result = handler.as_string();
    // inline markup nests correctly inside the link text
    assert!(
        result.contains("[**bold link**](https://example.com)"),
        "{}",
        result
    );
}

// Java: ToMarkdownContentHandlerTest#testInlineContentInStructuralContainersDoesNotThrow
#[test]
fn test_inline_content_in_structural_containers_does_not_throw() {
    // A parser may emit inline content directly inside a list/table container
    // (no list item / cell).
    for ops in [
        &["ul", "b", "#x", "/b", "/ul"][..],
        &["ol", "i", "#x", "/i", "/ol"],
        &["table", "tr", "b", "#x", "/b", "/tr", "/table"],
        &["table", "b", "#x", "/b", "/table"],
        &["table", "tr", "img", "/img", "/tr", "/table"],
        &["ul", "br", "/br", "/ul"],
        &["ul", "a", "#x", "/a", "/ul"],
        &["a", "h1", "#x", "/h1", "/a"],
        &["p", "table", "tr", "td", "#x", "/td", "/tr", "/table", "/p"],
        &["table", "ul", "li", "#x", "/li", "/ul", "/table"],
    ] {
        render_no_throw("structural", |h| script(h, ops));
    }
}

// Java: ToMarkdownContentHandlerTest#testTableAndListEdgeCasesDoNotThrow
#[test]
fn test_table_and_list_edge_cases_do_not_throw() {
    for ops in [
        &["table", "/table"][..],
        &["table", "th", "#x", "/th", "/table"],
        &["table", "tr", "td", "/td", "/tr", "/table"],
        &["td", "#x", "/td"],
        &["tr", "td", "#x", "/td", "/tr"],
        &["li", "#x", "/li"],
        &["ol", "li", "#a", "/li", "#stray", "li", "#b", "/li", "/ol"],
    ] {
        render_no_throw("edge case", |h| script(h, ops));
    }
}

// Java: ToMarkdownContentHandlerTest#testDeeplyNestedElementsDoNotThrow
#[test]
fn test_deeply_nested_elements_do_not_throw() {
    // pathologically deep nesting: the renderer walks the tree recursively
    for (element, depth) in [("blockquote", 1000), ("div", 2000)] {
        render_no_throw("deep", |h| {
            for _ in 0..depth {
                start_element(&mut *h, element);
            }
            chars(&mut *h, "deep");
            for _ in 0..depth {
                end_element(&mut *h, element);
            }
        });
    }
}

// Java: ToMarkdownContentHandlerTest#fuzzRandomCharacterContent (@RepeatedTest(200))
#[test]
fn fuzz_random_character_content() {
    // arbitrary character content on its own (no SafeContentHandler
    // upstream: the handler is public API)
    let mut rng = Rng::new();
    for _ in 0..200 {
        let text = random_text(&mut rng);

        let mut handler = ToMarkdownContentHandler::new();
        handler.start_document().unwrap();
        start_element(&mut handler, "p");
        chars(&mut handler, &text);
        end_element(&mut handler, "p");
        start_element(&mut handler, "table");
        start_element(&mut handler, "tr");
        start_element(&mut handler, "td");
        chars(&mut handler, &text);
        end_element(&mut handler, "td");
        end_element(&mut handler, "tr");
        end_element(&mut handler, "table");
        let mut atts = Attributes::new();
        atts.add_attribute("", "src", "src", "CDATA", &text);
        atts.add_attribute("", "alt", "alt", "CDATA", &text);
        start_element(&mut handler, "p");
        start_element_attr(&mut handler, "a", "href", &text);
        chars(&mut handler, &text);
        end_element(&mut handler, "a");
        start_element_atts(&mut handler, "img", &atts);
        end_element(&mut handler, "img");
        end_element(&mut handler, "p");
        handler.end_document().unwrap();
        let _ = handler.as_string();

        let mut handler = ToMarkdownContentHandler::with_stream(Vec::new(), "UTF-8").unwrap();
        handler.start_document().unwrap();
        start_element(&mut handler, "p");
        chars(&mut handler, &text);
        end_element(&mut handler, "p");
        handler.end_document().unwrap();
    }
}

// --- partial-content-on-abort (the OutputStream/Writer path used by tika-app -o) ---

// Java: ToMarkdownContentHandlerTest#testPartialContentWrittenToWriterOnAbort
#[test]
fn test_partial_content_written_to_writer_on_abort() {
    let writer = SharedWriter::default();
    let mut handler = ToMarkdownContentHandler::with_writer(writer.clone());
    handler.start_document().unwrap();
    start_element(&mut handler, "h1");
    chars(&mut handler, "Title");
    end_element(&mut handler, "h1");
    start_element(&mut handler, "p");
    chars(&mut handler, "Some body text.");
    end_element(&mut handler, "p");
    // Parser aborts here -- endDocument() is never called.
    assert!(
        writer.content().is_empty(),
        "nothing should be written before endDocument / partial flush"
    );

    handler.write_partial_content_if_unfinished().unwrap();

    let out = writer.content();
    assert!(
        out.contains("# Title"),
        "partial heading must be flushed: {out}"
    );
    assert!(
        out.contains("Some body text."),
        "partial body must be flushed: {out}"
    );
}

// Java: ToMarkdownContentHandlerTest#testPartialContentWrittenToOutputStreamOnAbort
#[test]
fn test_partial_content_written_to_output_stream_on_abort() {
    let baos = SharedStream::default();
    let mut handler = ToMarkdownContentHandler::with_stream(baos.clone(), "UTF-8").unwrap();
    handler.start_document().unwrap();
    start_element(&mut handler, "h1");
    chars(&mut handler, "Heading");
    end_element(&mut handler, "h1");
    // Parser aborts before endDocument.
    assert_eq!(
        0,
        baos.0.borrow().len(),
        "OutputStream is empty until flush"
    );

    handler.write_partial_content_if_unfinished().unwrap();

    let out = String::from_utf8(baos.0.borrow().clone()).unwrap();
    assert!(
        out.contains("# Heading"),
        "partial content must reach the OutputStream: {out}"
    );
}

// Java: ToMarkdownContentHandlerTest#testWritePartialIsIdempotentAfterEndDocument
#[test]
fn test_write_partial_is_idempotent_after_end_document() {
    let writer = SharedWriter::default();
    let mut handler = ToMarkdownContentHandler::with_writer(writer.clone());
    handler.start_document().unwrap();
    start_element(&mut handler, "h1");
    chars(&mut handler, "Done");
    end_element(&mut handler, "h1");
    handler.end_document().unwrap();

    let after_end = writer.content();
    // A finally-block flush after a successful parse must not double-render.
    handler.write_partial_content_if_unfinished().unwrap();
    assert_eq!(
        after_end,
        writer.content(),
        "writePartial after endDocument must be a no-op"
    );
}

// Java: ToMarkdownContentHandlerTest#testRenderBufferBoundaries
#[test]
fn test_render_buffer_boundaries() {
    // spans around Java's 8 KB render buffer
    for size in [8191, 8192, 8193, 16384, 40000] {
        let writer = SharedWriter::default();
        let mut handler = ToMarkdownContentHandler::with_writer(writer.clone());
        let run = "a".repeat(size);
        handler.start_document().unwrap();
        start_element(&mut handler, "p");
        chars(&mut handler, &run);
        end_element(&mut handler, "p");
        handler.end_document().unwrap();
        assert!(
            writer.content().contains(&run),
            "clean {size}-char run must survive buffering intact"
        );
    }
}
