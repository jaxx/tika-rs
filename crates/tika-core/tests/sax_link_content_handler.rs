// SPDX-License-Identifier: Apache-2.0

//! `LinkContentHandlerTest`, plus `Link` rendering and nesting checks.

use tika_core::sax::{Attributes, ContentHandler, Link, LinkContentHandler, XHTML};

fn atts(pairs: &[(&str, &str)]) -> Attributes {
    let mut atts = Attributes::new();
    for (name, value) in pairs {
        atts.add_attribute("", name, name, "", value);
    }
    atts
}

// Java: LinkContentHandlerTest#testWhitespaceCollapsing
#[test]
fn test_whitespace_collapsing() {
    let mut handler = LinkContentHandler::with_collapse_whitespace(true);
    handler.start_element(XHTML, "a", "", &atts(&[])).unwrap();
    // Java passes the array from offset 1: the leading '\n' is skipped
    let anchor_text = "\nNo white\n\t\tspace";
    handler.characters(&anchor_text[1..]).unwrap();
    handler.end_element(XHTML, "a", "").unwrap();
    assert_eq!("No white space", handler.links()[0].text());
}

// Java: LinkContentHandlerTest#testDefaultBehavior
#[test]
fn test_default_behavior() {
    let mut handler = LinkContentHandler::new();
    handler.start_element(XHTML, "a", "", &atts(&[])).unwrap();
    handler.characters(" anchor ").unwrap();
    handler.end_element(XHTML, "a", "").unwrap();
    assert_eq!(" anchor ", handler.links()[0].text());
}

// Java: LinkContentHandlerTest#testLinkTag
#[test]
fn test_link_tag() {
    let mut handler = LinkContentHandler::new();
    let atts = atts(&[
        ("href", "http://tika.apache.org/stylesheet.css"),
        ("rel", "stylesheet"),
    ]);
    handler.start_element(XHTML, "link", "", &atts).unwrap();
    handler.end_element(XHTML, "link", "").unwrap();
    assert_eq!(
        "http://tika.apache.org/stylesheet.css",
        handler.links()[0].uri()
    );
    assert_eq!("stylesheet", handler.links()[0].rel());
}

// Java: LinkContentHandlerTest#testIframeTag
#[test]
fn test_iframe_tag() {
    let mut handler = LinkContentHandler::new();
    let atts = atts(&[("src", "http://tika.apache.org/iframe.html")]);
    handler.start_element(XHTML, "iframe", "", &atts).unwrap();
    handler.end_element(XHTML, "iframe", "").unwrap();
    assert_eq!(
        "http://tika.apache.org/iframe.html",
        handler.links()[0].uri()
    );
}

// Java: LinkContentHandlerTest#testScriptTag
#[test]
fn test_script_tag() {
    let mut handler = LinkContentHandler::new();
    let atts = atts(&[("src", "http://tika.apache.org/script.js")]);
    handler.start_element(XHTML, "script", "", &atts).unwrap();
    handler.end_element(XHTML, "script", "").unwrap();
    assert_eq!("http://tika.apache.org/script.js", handler.links()[0].uri());
}

// Java: LinkContentHandlerTest#testEmbeddedScriptTag
#[test]
fn test_embedded_script_tag() {
    let mut handler = LinkContentHandler::new();
    // no "src" attribute implies it's an embedded script
    handler
        .start_element(XHTML, "script", "", &atts(&[]))
        .unwrap();
    handler.end_element(XHTML, "script", "").unwrap();
    assert!(handler.links().is_empty());
}

/// A hyperlinked image: the alt text goes to both builders, the image
/// closes first; non-XHTML elements are ignored.
#[test]
fn nested_image_link() {
    let mut handler = LinkContentHandler::new();
    let a = atts(&[("href", "http://x/"), ("title", "T"), ("rel", "nofollow")]);
    handler.start_element(XHTML, "a", "a", &a).unwrap();
    handler.characters("see ").unwrap();
    let img = atts(&[("src", "i.png"), ("alt", "pic")]);
    handler.start_element(XHTML, "img", "img", &img).unwrap();
    handler.end_element(XHTML, "img", "img").unwrap();
    handler
        .start_element("", "a", "a", &atts(&[("href", "y")]))
        .unwrap();
    handler.ignorable_whitespace(" ").unwrap();
    handler.end_element(XHTML, "a", "a").unwrap();

    let links = handler.links();
    assert_eq!(2, links.len());
    assert!(links[0].is_image());
    assert_eq!("pic", links[0].text());
    assert_eq!("<img src=\"i.png\" alt=\"pic\"/>", links[0].to_string());
    assert!(links[1].is_anchor());
    assert_eq!("see pic ", links[1].text());
    assert_eq!(
        "<a href=\"http://x/\" title=\"T\" rel=\"nofollow\">see pic </a>",
        links[1].to_string()
    );
}

#[test]
fn link_to_string() {
    let link = Link::new("link", "s.css", "", "");
    assert!(link.is_link());
    assert_eq!("<link href=\"s.css\"></link>", link.to_string());
    let img = Link::with_rel("img", "a.png", "t", "", "r");
    assert_eq!("<img src=\"a.png\" title=\"t\"/>", img.to_string());
    assert!(Link::new("iframe", "", "", "").is_iframe());
    assert!(Link::new("script", "", "", "").is_script());
    assert_eq!("script", Link::new("script", "", "", "").link_type());
}
