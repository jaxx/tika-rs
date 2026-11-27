// SPDX-License-Identifier: Apache-2.0

//! Tests for `MimeType`, `RootXML` and the magic clauses. Java has no unit
//! test classes for them (they are covered through `MimeTypesReaderTest`
//! and `MimeDetectionTest`, ported with `MimeTypes`).

use tika_core::mime::{Clause, Magic, MagicMatch, MediaType, MimeType, RootXml};

fn mt(s: &str) -> MediaType {
    MediaType::parse(s).unwrap()
}

fn string_match(value: &str, offset: &str) -> Clause {
    Clause::Match(MagicMatch::new(
        mt("text/x-test"),
        "string",
        Some(offset),
        Some(value),
        None,
    ))
}

#[test]
fn is_valid() {
    assert!(MimeType::is_valid("text/plain"));
    assert!(MimeType::is_valid("application/vnd.ms-word"));
    assert!(MimeType::is_valid("a/b"));
    for bad in [
        "",
        "text",
        "/plain",
        "text/",
        "a/b/c",
        "te xt/plain",
        "text/pl;ain",
        "t(ext/plain",
        "text/pl=in",
        "té/plain",
        "text/plain\u{7f}",
        "a[/b",
        "a?/b",
        "a\"/b",
    ] {
        assert!(!MimeType::is_valid(bad), "{bad:?}");
    }
}

#[test]
fn basic_accessors() {
    let mut t = MimeType::new(mt("image/jpeg"));
    assert_eq!("image/jpeg", t.get_name());
    assert_eq!("image/jpeg", t.to_string());
    assert_eq!("", t.get_description());
    assert_eq!("", t.get_acronym());
    assert_eq!("", t.get_uniform_type_identifier());
    assert!(t.get_links().is_empty());
    assert_eq!(0, t.get_min_length());
    assert!(!t.is_interpreted());

    t.set_description("JPEG");
    t.set_acronym("JPG");
    t.set_uniform_type_identifier("public.jpeg");
    t.add_link("http://a/".into());
    t.add_link("http://b/".into());
    t.set_interpreted(true);
    assert_eq!("JPEG", t.get_description());
    assert_eq!("JPG", t.get_acronym());
    assert_eq!("public.jpeg", t.get_uniform_type_identifier());
    assert_eq!(vec!["http://a/", "http://b/"], t.get_links());
    assert!(t.is_interpreted());
}

#[test]
fn extensions_keep_first_and_dedupe() {
    let mut t = MimeType::new(mt("image/jpeg"));
    assert_eq!("", t.get_extension());
    assert!(t.get_extensions().is_empty());
    t.add_extension(".jpg");
    t.add_extension(".jpeg");
    t.add_extension(".jpg");
    t.add_extension(".jpe");
    assert_eq!(".jpg", t.get_extension());
    assert_eq!(vec![".jpg", ".jpeg", ".jpe"], t.get_extensions());
}

#[test]
fn equality_and_order_follow_the_media_type() {
    let mut a = MimeType::new(mt("text/plain"));
    a.set_description("one");
    let b = MimeType::new(mt("text/plain"));
    let c = MimeType::new(mt("text/html"));
    assert_eq!(a, b);
    assert_ne!(a, c);
    assert!(c < a);
}

#[test]
fn root_xml() {
    let mut t = MimeType::new(mt("image/svg+xml"));
    assert!(!t.has_root_xml());
    assert!(!t.matches_xml(Some("http://www.w3.org/2000/svg"), Some("svg")));
    t.add_root_xml(Some("http://www.w3.org/2000/svg"), Some("svg"));
    assert!(t.has_root_xml());
    assert!(t.matches_xml(Some("http://www.w3.org/2000/svg"), Some("svg")));
    assert!(!t.matches_xml(None, Some("svg")));
    assert!(!t.matches_xml(Some("http://www.w3.org/2000/svg"), Some("g")));

    // An empty namespace only matches an empty (or null) namespace.
    t.add_root_xml(None, Some("html"));
    assert!(t.matches_xml(None, Some("html")));
    assert!(t.matches_xml(Some(""), Some("html")));
    assert!(!t.matches_xml(Some("urn:x"), Some("html")));
    // An empty local name only matches an empty one.
    t.add_root_xml(Some("urn:y"), Some(""));
    assert!(t.matches_xml(Some("urn:y"), None));
    assert!(!t.matches_xml(Some("urn:y"), Some("a")));

    let x = RootXml::new(t.get_type().clone(), Some("urn:y"), None);
    assert_eq!("image/svg+xml, urn:y, null", x.to_string());
    assert_eq!(Some("urn:y"), x.get_name_space_uri());
    assert_eq!(None, x.get_local_name());
}

#[test]
#[should_panic(expected = "Both namespaceURI and localName cannot be empty")]
fn root_xml_needs_a_name() {
    MimeType::new(mt("a/b")).add_root_xml(Some(""), None);
}

#[test]
fn clauses_eval_and_size() {
    let a = string_match("AB", "0");
    let b = string_match("CDE", "2");
    let x = string_match("X", "0");
    assert!(a.eval(b"ABCDE"));
    assert_eq!(2, a.size());

    let and = Clause::and(a.clone(), b.clone());
    assert!(and.eval(b"ABCDE"));
    assert!(!and.eval(b"ABCDX"));
    assert_eq!(5, and.size());

    let or = Clause::or(vec![x.clone(), b.clone()]);
    assert!(or.eval(b"ABCDE"));
    assert!(!or.eval(b"ABCD"));
    assert_eq!(3, or.size());

    let min = Clause::min_should_match(2, vec![a.clone(), x.clone(), b.clone()]);
    assert!(min.eval(b"ABCDE"));
    assert!(!min.eval(b"ABCDX"));
    assert_eq!(3, min.size());
}

#[test]
fn clause_to_string() {
    let a = string_match("AB", "0");
    let b = Clause::Match(MagicMatch::new(
        mt("text/x-test"),
        "regex",
        Some("0:8"),
        Some("x+"),
        Some("0xFF"),
    ));
    assert_eq!("text/x-test string 0 AB null", a.to_string());
    assert_eq!("text/x-test regex 0:8 x+ 0xFF", b.to_string());
    assert_eq!(
        "and[text/x-test string 0 AB null, text/x-test regex 0:8 x+ 0xFF]",
        Clause::and(a.clone(), b.clone()).to_string()
    );
    assert_eq!(
        "or[text/x-test string 0 AB null]",
        Clause::or(vec![a.clone()]).to_string()
    );
    assert_eq!(
        "minShouldMatch (min: 1) [text/x-test string 0 AB null]",
        Clause::min_should_match(1, vec![a.clone()]).to_string()
    );
    let m = Magic::new(mt("text/x-test"), 50, a);
    assert_eq!("[50/text/x-test string 0 AB null]", m.to_string());
}

#[test]
#[should_panic(expected = "clauses must be not null with size > 0")]
fn min_should_match_needs_clauses() {
    Clause::min_should_match(1, vec![]);
}

#[test]
#[should_panic(expected = "min (2) cannot be > clauses.size (1)")]
fn min_should_match_min_too_big() {
    Clause::min_should_match(2, vec![string_match("A", "0")]);
}

#[test]
#[should_panic(expected = "min cannot be <= 0: 0")]
fn min_should_match_min_positive() {
    Clause::min_should_match(0, vec![string_match("A", "0")]);
}

#[test]
fn magic_order() {
    let t = mt("text/x-test");
    let short = Magic::new(t.clone(), 50, string_match("A", "0"));
    let long = Magic::new(t.clone(), 50, string_match("ABC", "0"));
    let high = Magic::new(t.clone(), 60, string_match("A", "0"));
    let other = Magic::new(mt("text/a"), 50, string_match("A", "0"));
    let mut v = vec![other.clone(), short.clone(), long.clone(), high.clone()];
    v.sort();
    // Priority desc, then size desc, then type desc, then string desc.
    assert_eq!(vec![high, long, short.clone(), other], v);
    assert_eq!(50, short.get_priority());
    assert_eq!(&t, short.get_type());
    assert!(short.eval(b"AB"));
    assert_eq!(1, short.size());
}

#[test]
fn mime_type_magics() {
    let mut t = MimeType::new(mt("text/x-test"));
    assert!(!t.has_magic());
    assert!(t.get_magics().is_empty());
    assert!(!t.matches(b"AB"));
    t.add_magic(Magic::new(t.get_type().clone(), 50, string_match("X", "0")));
    t.add_magic(Magic::new(t.get_type().clone(), 50, string_match("B", "1")));
    assert!(t.has_magic());
    assert_eq!(2, t.get_magics().len());
    assert!(t.matches_magic(b"AB"));
    assert!(!t.matches(b"AC"));
}

#[test]
#[should_panic(expected = "Magic match pattern is null")]
fn magic_match_parses_lazily() {
    // Construction succeeds; Java parses (and throws) on first use.
    let m = MagicMatch::new(mt("a/b"), "string", None, None, None);
    let c = Clause::Match(m);
    assert_eq!("a/b string null null null", c.to_string());
    c.eval(b"x");
}
