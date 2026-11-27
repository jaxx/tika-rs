// SPDX-License-Identifier: Apache-2.0

//! Port of `XPathParserTest`, plus `MatchingContentHandler` extras.

use std::sync::Arc;

use tika_core::sax::xpath::{Matcher, MatchingContentHandler, XPathParser};
use tika_core::sax::{Attributes, ContentHandler, ToXmlContentHandler};

const NS: &str = "test namespace";

fn parser() -> XPathParser {
    let mut parser = XPathParser::new();
    parser.add_prefix(None, None);
    parser.add_prefix("prefix", NS);
    parser
}

fn is_fail(m: &Arc<Matcher>) -> bool {
    **m == Matcher::Fail
}

// Java: XPathParserTest#testText
#[test]
fn test_text() {
    let matcher = parser().parse("/text()");
    assert!(matcher.matches_text());
    assert!(!matcher.matches_element());
    assert!(!matcher.matches_attribute(NS, "name"));
    assert!(is_fail(&matcher.descend(NS, "name")));
}

// Java: XPathParserTest#testAnyAttribute
#[test]
fn test_any_attribute() {
    let matcher = parser().parse("/@*");
    assert!(!matcher.matches_text());
    assert!(!matcher.matches_element());
    assert!(matcher.matches_attribute(None, "name"));
    assert!(matcher.matches_attribute(NS, "name"));
    assert!(matcher.matches_attribute(NS, "eman"));
    assert!(is_fail(&matcher.descend(NS, "name")));
}

// Java: XPathParserTest#testNamedAttribute
#[test]
fn test_named_attribute() {
    let matcher = parser().parse("/@name");
    assert!(!matcher.matches_text());
    assert!(!matcher.matches_element());
    assert!(matcher.matches_attribute(None, "name"));
    assert!(!matcher.matches_attribute(NS, "name"));
    assert!(!matcher.matches_attribute(NS, "eman"));
    assert!(is_fail(&matcher.descend(NS, "name")));
}

// Java: XPathParserTest#testPrefixedAttribute
#[test]
fn test_prefixed_attribute() {
    let matcher = parser().parse("/@prefix:name");
    assert!(!matcher.matches_text());
    assert!(!matcher.matches_element());
    assert!(!matcher.matches_attribute(None, "name"));
    assert!(matcher.matches_attribute(NS, "name"));
    assert!(!matcher.matches_attribute(NS, "eman"));
    assert!(is_fail(&matcher.descend(NS, "name")));
}

// Java: XPathParserTest#testAnyElement
#[test]
fn test_any_element() {
    let mut matcher = parser().parse("/*");
    assert!(!matcher.matches_text());
    assert!(!matcher.matches_element());
    assert!(!matcher.matches_attribute(None, "name"));
    assert!(!matcher.matches_attribute(NS, "name"));
    assert!(!matcher.matches_attribute(NS, "eman"));
    matcher = matcher.descend(NS, "name");
    assert!(!matcher.matches_text());
    assert!(matcher.matches_element());
    assert!(!matcher.matches_attribute(None, "name"));
    assert!(!matcher.matches_attribute(NS, "name"));
    assert!(!matcher.matches_attribute(NS, "eman"));
    assert!(is_fail(&matcher.descend(NS, "name")));
}

// Java: XPathParserTest#testNamedElement
#[test]
fn test_named_element() {
    let mut matcher = parser().parse("/name");
    assert!(!matcher.matches_text());
    assert!(!matcher.matches_element());
    assert!(!matcher.matches_attribute(None, "name"));
    assert!(!matcher.matches_attribute(NS, "name"));
    assert!(!matcher.matches_attribute(NS, "eman"));
    assert!(is_fail(&matcher.descend(NS, "name")));
    assert!(is_fail(&matcher.descend(None, "enam")));
    matcher = matcher.descend(None, "name");
    assert!(!matcher.matches_text());
    assert!(matcher.matches_element());
    assert!(!matcher.matches_attribute(None, "name"));
    assert!(!matcher.matches_attribute(NS, "name"));
    assert!(!matcher.matches_attribute(NS, "eman"));
}

// Java: XPathParserTest#testPrefixedElement
#[test]
fn test_prefixed_element() {
    let mut matcher = parser().parse("/prefix:name");
    assert!(!matcher.matches_text());
    assert!(!matcher.matches_element());
    assert!(!matcher.matches_attribute(None, "name"));
    assert!(!matcher.matches_attribute(NS, "name"));
    assert!(!matcher.matches_attribute(NS, "eman"));
    assert!(is_fail(&matcher.descend(None, "name")));
    assert!(is_fail(&matcher.descend(NS, "enam")));
    matcher = matcher.descend(NS, "name");
    assert!(!matcher.matches_text());
    assert!(matcher.matches_element());
    assert!(!matcher.matches_attribute(None, "name"));
    assert!(!matcher.matches_attribute(NS, "name"));
    assert!(!matcher.matches_attribute(NS, "eman"));
}

#[test]
fn unknown_prefixes_and_syntax_fail() {
    let p = XPathParser::new();
    // no null prefix registered: unprefixed names match nothing
    assert!(is_fail(&p.parse("/name")));
    assert!(is_fail(&p.parse("/@name")));
    assert!(is_fail(&p.parse("///a")));
    assert!(is_fail(&p.parse("a")));
    assert_eq!(Matcher::Element, *p.parse(""));
}

#[test]
fn subtree_keeps_identity_when_nothing_changes() {
    let m = parser().parse("//name");
    // another element: the same subtree matcher
    assert!(Arc::ptr_eq(&m, &m.descend(None, "other")));
    // the named one: a composite of the match and the subtree
    let d = m.descend(None, "name");
    assert!(d.matches_element());
    assert!(matches!(&*d, Matcher::Composite(_, s) if Arc::ptr_eq(s, &m)));
}

fn atts(pairs: &[(&str, &str)]) -> Attributes {
    let mut a = Attributes::new();
    for (name, value) in pairs {
        a.add_attribute("", name, name, "CDATA", value);
    }
    a
}

/// Only the body subtree and the selected attributes pass; an element
/// with a matching attribute is passed whole from then on.
#[test]
fn matching_handler_filters_events() {
    let mut p = XPathParser::new();
    p.add_prefix(None, "");
    let mut out = ToXmlContentHandler::new();
    {
        let mut h = MatchingContentHandler::new(&mut out, p.parse("/html/body/descendant::node()"));
        h.start_element("", "html", "html", &Attributes::new())
            .unwrap();
        h.characters("skip").unwrap();
        h.start_element("", "body", "body", &atts(&[("class", "b")]))
            .unwrap();
        h.characters("a").unwrap();
        h.start_element("", "p", "p", &atts(&[("id", "1")]))
            .unwrap();
        h.processing_instruction("pi", "dropped").unwrap();
        h.characters("b").unwrap();
        h.end_element("", "p", "p").unwrap();
        h.end_element("", "body", "body").unwrap();
        h.end_element("", "html", "html").unwrap();
        // unbalanced end: the stack is empty, nothing breaks
        h.end_element("", "x", "x").unwrap();
    }
    assert_eq!("a<p id=\"1\">b</p>", out.as_string());

    let mut out = ToXmlContentHandler::new();
    {
        let mut h = MatchingContentHandler::new(&mut out, p.parse("//@id"));
        h.start_element("", "a", "a", &atts(&[("id", "1"), ("x", "2")]))
            .unwrap();
        h.start_element("", "b", "b", &Attributes::new()).unwrap();
        h.end_element("", "b", "b").unwrap();
        h.characters("t").unwrap();
        h.end_element("", "a", "a").unwrap();
    }
    assert_eq!("<a id=\"1\" />", out.as_string());
}
