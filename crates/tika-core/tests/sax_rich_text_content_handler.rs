// SPDX-License-Identifier: Apache-2.0

//! `RichTextContentHandlerTest`.

use tika_core::java::io::OutputStreamWriter;
use tika_core::metadata::Metadata;
use tika_core::sax::{Attributes, ContentHandler, RichTextContentHandler, XhtmlContentHandler};

/// An element with one attribute (`addAttribute("", "", name, "", value)`:
/// no local name) inside an otherwise empty document.
fn rich_text(element: &str, attribute: &str, value: &str) -> String {
    let mut buffer = Vec::new();
    {
        let metadata = Metadata::new();
        let mut xhtml = XhtmlContentHandler::new(
            RichTextContentHandler::new(OutputStreamWriter::utf8(&mut buffer)),
            &metadata,
        );
        xhtml.start_document().unwrap();
        let mut attributes = Attributes::new();
        attributes.add_attribute("", "", attribute, "", value);
        xhtml.start_element_attrs(element, &attributes).unwrap();
        xhtml.end_document().unwrap();
    }
    String::from_utf8(buffer).unwrap()
}

// Java: RichTextContentHandlerTest#aTagTest
#[test]
fn a_tag_test() {
    assert_eq!("\n\n\n\n[bookmark: value]", rich_text("a", "name", "value"));
}

// Java: RichTextContentHandlerTest#imgTagTest
#[test]
fn img_tag_test() {
    assert_eq!("\n\n\n\n[image: value]", rich_text("img", "alt", "value"));
}

/// Other elements and attributes add nothing.
#[test]
fn other_attributes_add_nothing() {
    assert_eq!("\n\n\n\n", rich_text("a", "href", "x"));
    assert_eq!("\n\n\n\n", rich_text("p", "alt", "x"));
}
