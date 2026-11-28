// SPDX-License-Identifier: Apache-2.0

//! `TextAndAttributeContentHandler` (no Java test class).

use tika_core::sax::{
    Attributes, ContentHandler, TextAndAttributeContentHandler, WriteOutContentHandler, XHTML,
};

fn atts(pairs: &[(&str, &str)]) -> Attributes {
    let mut atts = Attributes::new();
    for (name, value) in pairs {
        atts.add_attribute("", name, name, "CDATA", value);
    }
    atts
}

fn run(spaces: bool, f: impl FnOnce(&mut TextAndAttributeContentHandler)) -> String {
    let mut out = WriteOutContentHandler::default();
    {
        let mut handler = TextAndAttributeContentHandler::with_spaces(&mut out, spaces);
        f(&mut handler);
    }
    out.as_string()
}

/// Element name, then each attribute name and value, each trimmed and
/// followed by a space; markup itself is dropped.
#[test]
fn attributes_become_text() {
    let text = run(false, |h| {
        h.start_document().unwrap();
        let a = atts(&[("href", " http://x/ "), ("title", "T")]);
        h.start_element(XHTML, " a ", "a", &a).unwrap();
        h.characters("link").unwrap();
        h.end_element(XHTML, "a", "a").unwrap();
        h.start_element(XHTML, "p", "p", &atts(&[])).unwrap();
        h.characters("plain").unwrap();
        h.end_element(XHTML, "p", "p").unwrap();
        h.end_document().unwrap();
    });
    assert_eq!("a href http://x/ title T linkplain", text);
}

/// With spaces between elements, the space comes before the name.
#[test]
fn space_between_elements_comes_first() {
    let text = run(true, |h| {
        h.start_element(XHTML, "img", "img", &atts(&[("alt", "pic")]))
            .unwrap();
        h.start_element(XHTML, "b", "b", &atts(&[])).unwrap();
        h.characters("x").unwrap();
    });
    assert_eq!(" img alt pic  x", text);
}
