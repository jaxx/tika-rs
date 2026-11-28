// SPDX-License-Identifier: Apache-2.0

//! `ExpandedTitleContentHandler` and `StoppingEarlyException` (no Java
//! test classes).

use tika_core::error::TikaError;
use tika_core::sax::{
    Attributes, ContentHandler, ExpandedTitleContentHandler, ToHtmlContentHandler, XHTML,
};

/// An empty title with an empty `characters` call is written open and
/// closed (TIKA-725), as the JDK serializer under Java's hack writes it.
#[test]
fn empty_title_is_expanded() {
    let mut html = ToHtmlContentHandler::new();
    {
        let mut h = ExpandedTitleContentHandler::new(&mut html);
        h.start_document().unwrap();
        h.start_prefix_mapping("", XHTML).unwrap();
        h.start_element(XHTML, "title", "title", &Attributes::new())
            .unwrap();
        h.characters("").unwrap();
        h.end_element(XHTML, "title", "title").unwrap();
        h.end_document().unwrap();
    }
    assert_eq!(
        format!("<title xmlns=\"{XHTML}\"></title>"),
        html.as_string()
    );
}

#[test]
fn stopping_early_is_a_sax_exception() {
    let e = TikaError::StoppingEarly;
    assert!(e.is_sax_exception());
    assert!(!e.is_tika_exception());
    assert_eq!(
        "org.apache.tika.sax.StoppingEarlyException",
        e.java_to_string()
    );
}
