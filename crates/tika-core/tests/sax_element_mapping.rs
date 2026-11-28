// SPDX-License-Identifier: Apache-2.0

//! `ElementMappingContentHandler` and `EndDocumentShieldingContentHandler`
//! (no Java test classes).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use tika_core::detect::QName;
use tika_core::sax::{
    Attributes, ContentHandler, ElementMappingContentHandler, EndDocumentShieldingContentHandler,
    SaxResult, TargetElement, XHTML,
};

const TEXT_NS: &str = "urn:oasis:names:tc:opendocument:xmlns:text:1.0";
const XLINK: &str = "http://www.w3.org/1999/xlink";

/// Records each event as a line.
#[derive(Clone, Default)]
struct Events(Rc<RefCell<Vec<String>>>);

impl ContentHandler for Events {
    fn start_element(&mut self, uri: &str, local: &str, q: &str, atts: &Attributes) -> SaxResult {
        let mut line = format!("start {{{uri}}}{local} {q}");
        for i in 0..atts.get_length() {
            line.push_str(&format!(
                " {{{}}}{}|{}|{}={}",
                atts.get_uri(i).unwrap(),
                atts.get_local_name(i).unwrap(),
                atts.get_q_name(i).unwrap(),
                atts.get_type(i).unwrap(),
                atts.get_value(i).unwrap()
            ));
        }
        self.0.borrow_mut().push(line);
        Ok(())
    }
    fn end_element(&mut self, uri: &str, local: &str, q: &str) -> SaxResult {
        self.0
            .borrow_mut()
            .push(format!("end {{{uri}}}{local} {q}"));
        Ok(())
    }
    fn characters(&mut self, ch: &str) -> SaxResult {
        self.0.borrow_mut().push(format!("text {ch}"));
        Ok(())
    }
    fn end_document(&mut self) -> SaxResult {
        self.0.borrow_mut().push("endDocument".to_string());
        Ok(())
    }
}

fn mappings() -> Arc<HashMap<QName, TargetElement>> {
    let mut a_attributes = HashMap::new();
    a_attributes.insert(QName::new(XLINK, "href"), QName::new("", "href"));
    Arc::new(HashMap::from([
        (QName::new(TEXT_NS, "p"), TargetElement::new(XHTML, "p")),
        (
            QName::new(TEXT_NS, "a"),
            TargetElement::with_attributes(QName::new(XHTML, "a"), a_attributes),
        ),
    ]))
}

/// Mapped elements are renamed and keep only their mapped attributes,
/// renamed; unmapped elements vanish, their text stays.
#[test]
fn maps_elements_and_attributes() {
    let events = Events::default();
    {
        let mut h = ElementMappingContentHandler::new(events.clone(), mappings());
        h.start_element(TEXT_NS, "p", "text:p", &Attributes::new())
            .unwrap();
        h.start_element(TEXT_NS, "span", "text:span", &Attributes::new())
            .unwrap();
        let mut atts = Attributes::new();
        atts.add_attribute(XLINK, "type", "xlink:type", "CDATA", "simple");
        atts.add_attribute(XLINK, "href", "xlink:href", "CDATA", "http://x/");
        h.start_element(TEXT_NS, "a", "text:a", &atts).unwrap();
        h.characters("hi").unwrap();
        h.end_element(TEXT_NS, "a", "text:a").unwrap();
        h.end_element(TEXT_NS, "span", "text:span").unwrap();
        h.end_element(TEXT_NS, "p", "text:p").unwrap();
    }
    assert_eq!(
        vec![
            format!("start {{{XHTML}}}p p"),
            format!("start {{{XHTML}}}a a {{}}href|href|CDATA=http://x/"),
            "text hi".to_string(),
            format!("end {{{XHTML}}}a a"),
            format!("end {{{XHTML}}}p p"),
        ],
        *events.0.borrow()
    );
}

/// `endDocument` is only noted until `reallyEndDocument`.
#[test]
fn end_document_is_shielded() {
    let events = Events::default();
    let mut h = EndDocumentShieldingContentHandler::new(events.clone());
    assert!(!h.is_end_document_was_called());
    h.characters("a").unwrap();
    h.end_document().unwrap();
    assert!(h.is_end_document_was_called());
    assert_eq!(vec!["text a".to_string()], *events.0.borrow());
    h.really_end_document().unwrap();
    assert_eq!(
        vec!["text a".to_string(), "endDocument".to_string()],
        *events.0.borrow()
    );
}
