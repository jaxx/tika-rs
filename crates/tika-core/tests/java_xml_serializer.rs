// SPDX-License-Identifier: Apache-2.0

//! Not a Java test: the JDK's identity `TransformerHandler` output,
//! recorded by `tools/xml/TransformerProbe.java` on JDK 21 into
//! `fixtures/jdk_transformer.txt`. Each case replays the probe's SAX
//! script; keep the two in step.

use std::collections::HashMap;

use tika_core::java::xml::{OutputMethod, TransformerHandler};
use tika_core::sax::{Attributes, ContentHandler, SaxResult};

/// A SAX event script replayed into a handler.
type BoxedScript = Box<dyn Fn(&mut dyn ContentHandler) -> SaxResult>;

const X: &str = "http://www.w3.org/1999/xhtml";
const PI_DISABLE: &str = "javax.xml.transform.disable-output-escaping";
const PI_ENABLE: &str = "javax.xml.transform.enable-output-escaping";

fn atts(kv: &[&str]) -> Attributes {
    let mut a = Attributes::new();
    for p in kv.chunks(2) {
        a.add_attribute("", p[0], p[0], "CDATA", p[1]);
    }
    a
}

fn start(h: &mut dyn ContentHandler, n: &str, a: &[&str]) -> SaxResult {
    h.start_element(X, n, n, &atts(a))
}

fn end(h: &mut dyn ContentHandler, n: &str) -> SaxResult {
    h.end_element(X, n, n)
}

/// `TransformerProbe.doc`.
fn doc(h: &mut dyn ContentHandler, text: &str, attr: &str) -> SaxResult {
    h.start_document()?;
    h.start_prefix_mapping("", X)?;
    start(h, "html", &[])?;
    h.ignorable_whitespace("\n")?;
    start(h, "head", &[])?;
    h.ignorable_whitespace("\n")?;
    start(h, "meta", &["name", "k", "content", attr])?;
    end(h, "meta")?;
    h.ignorable_whitespace("\n")?;
    start(h, "title", &[])?;
    h.characters("T&<>\"'")?;
    end(h, "title")?;
    h.ignorable_whitespace("\n")?;
    end(h, "head")?;
    h.ignorable_whitespace("\n")?;
    start(h, "body", &[])?;
    start(h, "p", &["class", "c"])?;
    h.characters(text)?;
    end(h, "p")?;
    h.ignorable_whitespace("\n")?;
    start(h, "div", &[])?;
    start(h, "br", &[])?;
    end(h, "br")?;
    start(h, "img", &["src", "a b.png", "alt", ""])?;
    end(h, "img")?;
    start(h, "p", &[])?;
    end(h, "p")?;
    h.characters("tail")?;
    start(h, "b", &[])?;
    h.characters("x")?;
    start(h, "i", &[])?;
    h.characters("y")?;
    end(h, "i")?;
    end(h, "b")?;
    end(h, "div")?;
    h.ignorable_whitespace("\n")?;
    h.start_prefix_mapping("o", "urn:o")?;
    let mut na = Attributes::new();
    na.add_attribute("urn:o", "z", "o:z", "CDATA", "1");
    h.start_element("urn:o", "q", "o:q", &na)?;
    h.characters("ns")?;
    h.end_element("urn:o", "q", "o:q")?;
    h.end_prefix_mapping("o")?;
    h.start_element("", "plain", "plain", &atts(&["a", "1"]))?;
    h.characters("np")?;
    h.end_element("", "plain", "plain")?;
    start(h, "script", &[])?;
    h.characters("if (a < b && c > d) {}")?;
    end(h, "script")?;
    start(h, "pre", &[])?;
    h.characters("  a\n  b")?;
    end(h, "pre")?;
    end(h, "body")?;
    end(h, "html")?;
    h.end_prefix_mapping("")?;
    h.end_document()
}

/// `TransformerProbe.emptyTitle`.
fn empty_title(h: &mut dyn ContentHandler) -> SaxResult {
    h.start_document()?;
    h.start_prefix_mapping("", X)?;
    start(h, "html", &[])?;
    h.ignorable_whitespace("\n")?;
    start(h, "head", &[])?;
    h.ignorable_whitespace("\n")?;
    start(h, "title", &[])?;
    h.characters("")?;
    end(h, "title")?;
    h.ignorable_whitespace("\n")?;
    end(h, "head")?;
    h.ignorable_whitespace("\n")?;
    start(h, "body", &[])?;
    h.characters("")?;
    end(h, "body")?;
    end(h, "html")?;
    h.end_prefix_mapping("")?;
    h.end_document()
}

/// `TransformerProbe.misc`.
fn misc(h: &mut dyn ContentHandler) -> SaxResult {
    h.start_document()?;
    h.processing_instruction("pi", "top")?;
    h.start_element(X, "root", "root", &atts(&[]))?;
    h.processing_instruction("a", "b ?> c")?;
    h.processing_instruction("e", "")?;
    h.processing_instruction("s", " lead")?;
    h.characters("t1")?;
    start(h, "k", &["xml:space", "preserve"])?;
    h.characters("\n  kept  \n")?;
    start(h, "k2", &[])?;
    h.characters(" in ")?;
    end(h, "k2")?;
    end(h, "k")?;
    start(h, "u", &[])?;
    h.start_element("urn:u", "v", "u:v", &atts(&[]))?;
    h.end_element("urn:u", "v", "u:v")?;
    end(h, "u")?;
    h.processing_instruction(PI_DISABLE, "")?;
    h.characters("<raw&>")?;
    h.processing_instruction(PI_ENABLE, "")?;
    h.characters("<esc&>")?;
    h.end_element(X, "root", "root")?;
    h.characters("after\r\u{e9}")?;
    h.end_document()
}

/// `TransformerProbe.hex`.
fn hex(b: &[u8]) -> String {
    let mut s = String::new();
    for &c in b {
        if (0x20..0x7f).contains(&c) && c != b'{' {
            s.push(char::from(c));
        } else if c == b'\n' {
            s.push_str("{n}\n");
        } else {
            s.push_str(&format!("{{{c:02x}}}"));
        }
    }
    s
}

type Script = fn(&mut dyn ContentHandler) -> SaxResult;

fn run(
    method: OutputMethod,
    indent: bool,
    enc: Option<&str>,
    title: bool,
    script: Script,
) -> String {
    let mut out = Vec::new();
    let result = {
        let mut th = TransformerHandler::new(&mut out, method, indent, enc).unwrap();
        th.set_expanded_title(title);
        script(&mut th)
    };
    match result {
        Ok(()) => hex(&out),
        Err(e) => format!("ERROR {e}"),
    }
}

/// The fixture: label → output (the probe's `println` newline dropped).
fn expected() -> HashMap<String, String> {
    let text = include_str!("fixtures/jdk_transformer.txt").replace("\r\n", "\n");
    let mut cases = HashMap::new();
    for block in text.split("=== ").skip(1) {
        let (label, body) = block.split_once('\n').unwrap();
        let body = body.strip_suffix('\n').unwrap_or(body);
        cases.insert(label.to_string(), body.to_string());
    }
    cases
}

const TEXT: &str =
    "a&b<c>d\"e'f \u{e9} \u{1F600} \t|\r|\n| \u{2028} \u{7f} \u{85} \u{a0} ]]> \u{20ac}";
const ATTR: &str = "v&<>\"' \t|\n|\r| \u{e9} \u{1F600} \u{a0}";

#[test]
fn matches_the_jdk() {
    let cases = expected();
    let mut checked = 0;
    let mut check = |label: &str, actual: String| {
        let want = cases
            .get(label)
            .unwrap_or_else(|| panic!("no fixture case {label}"));
        assert_eq!(*want, actual, "{label}");
        checked += 1;
    };
    for (name, m) in [("xml", OutputMethod::Xml), ("html", OutputMethod::Html)] {
        let t = m == OutputMethod::Html;
        let with = |text: &'static str, attr: &'static str| -> BoxedScript {
            Box::new(move |h| doc(h, text, attr))
        };
        let cases: Vec<(&str, bool, Option<&str>, bool, BoxedScript)> = vec![
            ("indent=no", false, None, t, with(TEXT, ATTR)),
            ("indent=yes", true, None, t, with(TEXT, ATTR)),
            ("ISO-8859-1", false, Some("ISO-8859-1"), t, with(TEXT, ATTR)),
            ("US-ASCII", false, Some("US-ASCII"), t, with(TEXT, ATTR)),
            ("UTF-16", false, Some("UTF-16"), t, with("x", "y")),
            ("utf-8", false, Some("utf-8"), t, with("x", "y")),
            ("latin1", false, Some("latin1"), t, with("x", "y")),
            ("nul", false, None, t, with("a\u{0}b", "y")),
            ("ctl1", false, None, t, with("a\u{1}b", "y")),
            ("ctl1-attr", false, None, t, with("x", "a\u{1}b")),
            (
                "del-attr",
                false,
                Some("US-ASCII"),
                t,
                with("x", "\u{7f}\u{85}"),
            ),
            ("notitle", false, None, false, with("x", "y")),
            ("empty-title", false, None, t, Box::new(empty_title)),
            (
                "empty-title indent=yes",
                true,
                None,
                t,
                Box::new(empty_title),
            ),
            (
                "empty-title plain",
                false,
                None,
                false,
                Box::new(empty_title),
            ),
            (
                "empty-title plain indent=yes",
                true,
                None,
                false,
                Box::new(empty_title),
            ),
            ("misc", false, None, false, Box::new(misc)),
            ("misc indent=yes", true, None, false, Box::new(misc)),
        ];
        for (label, indent, enc, title, script) in cases {
            let mut out = Vec::new();
            let result = {
                let mut th = TransformerHandler::new(&mut out, m, indent, enc).unwrap();
                th.set_expanded_title(title);
                script(&mut th)
            };
            let actual = match result {
                Ok(()) => hex(&out),
                Err(e) => format!("ERROR {e}"),
            };
            check(&format!("{name} {label}"), actual);
        }
    }
    check(
        "xml nul indent=yes",
        run(OutputMethod::Xml, true, None, false, |h| {
            doc(h, "a\u{0}b", "y")
        }),
    );
    check(
        "html indent=yes notitle",
        run(OutputMethod::Html, true, None, false, |h| doc(h, "x", "y")),
    );
    assert_eq!(cases.len(), checked, "every fixture case is replayed");
}
