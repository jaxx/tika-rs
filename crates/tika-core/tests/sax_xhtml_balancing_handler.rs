// SPDX-License-Identifier: Apache-2.0

//! Port of `XHTMLBalancingHandlerTest`, plus `StrictXHTMLValidator`'s
//! checks (no Java test class of its own).

use tika_core::sax::{
    Attributes, BasicContentHandlerFactory, ContentHandler, ContentHandlerFactory, DefaultHandler,
    HandlerType, StrictXhtmlValidator, ToXmlContentHandler, XhtmlBalancingHandler,
};

fn no_atts() -> Attributes {
    Attributes::new()
}

// Java: XHTMLBalancingHandlerTest#happyPathIsPassthrough
#[test]
fn happy_path_is_passthrough() {
    let mut out = ToXmlContentHandler::new();
    let mut balancer = XhtmlBalancingHandler::new(&mut out);

    balancer.start_document().unwrap();
    balancer.start_element("", "p", "p", &no_atts()).unwrap();
    balancer.characters("hello").unwrap();
    balancer.end_element("", "p", "p").unwrap();
    balancer.end_document().unwrap();

    assert_eq!(0, balancer.open_element_count());
    // no drain needed: the stack is already empty
    balancer.drain_open_elements().unwrap();
    drop(balancer);
    let xml = out.as_string();
    assert!(xml.contains("<p>hello</p>"), "{xml}");
}

// Java: XHTMLBalancingHandlerTest#drainClosesElementsInReverseOpenOrder
#[test]
fn drain_closes_elements_in_reverse_open_order() {
    let mut out = ToXmlContentHandler::new();
    let mut balancer = XhtmlBalancingHandler::new(&mut out);

    balancer.start_document().unwrap();
    balancer
        .start_element("", "div", "div", &no_atts())
        .unwrap();
    balancer.start_element("", "p", "p", &no_atts()).unwrap();
    balancer
        .start_element("", "span", "span", &no_atts())
        .unwrap();
    balancer.characters("oops").unwrap();

    // an exception mid-element: the caller drains
    assert_eq!(3, balancer.open_element_count());
    balancer.drain_open_elements().unwrap();
    assert_eq!(0, balancer.open_element_count());

    balancer.end_document().unwrap();
    drop(balancer);

    let xml = out.as_string();
    let span = xml.find("</span>");
    let p = xml.find("</p>");
    let div = xml.find("</div>");
    assert!(
        span.is_some() && p > span && div > p,
        "expected </span></p></div> order, got: {xml}"
    );
}

// Java: XHTMLBalancingHandlerTest#drainEmitsMatchingUriAndQName
#[test]
fn drain_emits_matching_uri_and_q_name() {
    let mut out = ToXmlContentHandler::new();
    let mut balancer = XhtmlBalancingHandler::new(&mut out);

    balancer.start_document().unwrap();
    balancer
        .start_prefix_mapping("h", "http://example.com/ns")
        .unwrap();
    balancer
        .start_element("http://example.com/ns", "wrap", "h:wrap", &no_atts())
        .unwrap();
    // content, so the serializer cannot collapse to a self-closing tag
    balancer.characters("x").unwrap();
    balancer.drain_open_elements().unwrap();
    balancer.end_prefix_mapping("h").unwrap();
    balancer.end_document().unwrap();
    drop(balancer);

    let xml = out.as_string();
    assert!(
        xml.contains("</h:wrap>"),
        "expected qualified close </h:wrap>, got: {xml}"
    );
}

// Java: XHTMLBalancingHandlerTest#drainIsIdempotent
#[test]
fn drain_is_idempotent() {
    let mut out = ToXmlContentHandler::new();
    let mut balancer = XhtmlBalancingHandler::new(&mut out);

    balancer.start_document().unwrap();
    balancer.start_element("", "p", "p", &no_atts()).unwrap();
    balancer.drain_open_elements().unwrap();
    balancer.drain_open_elements().unwrap(); // second call: no-op
    balancer.end_document().unwrap();
    assert_eq!(0, balancer.open_element_count());
}

// Java: XHTMLBalancingHandlerTest#downstreamValidatorStillCatchesMismatchedEndElement
#[test]
fn downstream_validator_still_catches_mismatched_end_element() {
    // the balancer must not silently fix a bad sequence: the validator
    // around the real handler still sees the excess end element
    let out = ToXmlContentHandler::new();
    let validator = StrictXhtmlValidator::new(out);
    let mut balancer = XhtmlBalancingHandler::new(validator);

    balancer.start_document().unwrap();
    balancer.start_element("", "p", "p", &no_atts()).unwrap();
    balancer.end_element("", "p", "p").unwrap();
    let err = balancer.end_element("", "p", "p").unwrap_err();
    assert!(err.is_sax_exception(), "{err}");
}

// ---- StrictXHTMLValidator ----

fn message(e: tika_core::error::TikaError) -> String {
    e.to_string()
}

#[test]
fn validator_rejects_malformed_streams() {
    let mut v = StrictXhtmlValidator::new(DefaultHandler);
    v.start_document().unwrap();
    assert_eq!(
        "StrictXHTMLValidator: startDocument called twice",
        message(v.start_document().unwrap_err())
    );
    v.start_element("", "div", "div", &no_atts()).unwrap();
    v.start_element("", "p", "p", &no_atts()).unwrap();
    assert_eq!(
        "StrictXHTMLValidator: endElement </div> does not match topmost open element <p>",
        message(v.end_element("", "div", "div").unwrap_err())
    );
    assert_eq!(
        "StrictXHTMLValidator: endDocument with 1 unclosed element(s); topmost was <div>",
        message(v.end_document().unwrap_err())
    );
    v.end_element("", "div", "div").unwrap();
    assert_eq!(
        "StrictXHTMLValidator: endElement </p> with no matching startElement",
        message(v.end_element("", "p", "p").unwrap_err())
    );
    v.end_document().unwrap();
    assert_eq!(
        "StrictXHTMLValidator: characters arrived after endDocument",
        message(v.characters("x").unwrap_err())
    );
    assert_eq!(
        "StrictXHTMLValidator: endDocument called twice",
        message(v.end_document().unwrap_err())
    );
}

#[test]
fn validator_matches_on_q_name_or_uri_and_local_name() {
    let mut v = StrictXhtmlValidator::new(DefaultHandler);
    v.start_element("u", "a", "x:a", &no_atts()).unwrap();
    v.end_element("", "", "x:a").unwrap();
    v.start_element("u", "a", "x:a", &no_atts()).unwrap();
    v.end_element("u", "a", "").unwrap();
}

#[test]
fn validator_rejects_duplicate_attributes() {
    let mut v = StrictXhtmlValidator::new(DefaultHandler);
    let mut atts = Attributes::new();
    atts.add_attribute("", "class", "class", "CDATA", "a");
    atts.add_attribute("", "class", "class", "CDATA", "b");
    assert_eq!(
        "StrictXHTMLValidator: duplicate attribute on <p>: class",
        message(v.start_element("", "p", "p", &atts).unwrap_err())
    );
    let mut atts = Attributes::new();
    atts.add_attribute("u1", "id", "x:id", "CDATA", "a");
    atts.add_attribute("u2", "id", "x:id", "CDATA", "b");
    assert_eq!(
        "StrictXHTMLValidator: duplicate attribute qname on <p>: x:id",
        message(v.start_element("", "p", "p", &atts).unwrap_err())
    );
}

#[test]
fn factory_validates_when_asked() {
    let mut factory = BasicContentHandlerFactory::new(HandlerType::Xml, -1);
    factory.set_validate_xhtml(true);
    let mut h = factory.create_handler(None);
    h.start_document().unwrap();
    h.start_element("", "p", "p", &no_atts()).unwrap();
    assert!(h.end_element("", "b", "b").is_err());
}
