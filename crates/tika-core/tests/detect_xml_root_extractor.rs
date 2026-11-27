// SPDX-License-Identifier: Apache-2.0

//! Tests for `XmlRootExtractor` (Java has no unit test class; it is covered
//! by `MimeDetectionTest` and the detection goldens). Expectations follow
//! the JDK's Xerces: any well-formedness error before the root means none.

use tika_core::detect::{QName, XmlRootExtractor};

fn root(xml: impl AsRef<[u8]>) -> Option<QName> {
    XmlRootExtractor::new().extract_root_element(xml.as_ref())
}

fn q(ns: &str, local: &str) -> Option<QName> {
    Some(QName::new(ns, local))
}

#[test]
fn plain_roots() {
    assert_eq!(q("", "html"), root("<html><body>"));
    assert_eq!(q("", "a"), root("<a/>"));
    assert_eq!(q("", "a"), root("  \r\n<a  x='1' y = \"2\" >"));
    assert_eq!(
        q("http://www.w3.org/2000/svg", "svg"),
        root(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?><svg xmlns="http://www.w3.org/2000/svg">"#
        )
    );
}

#[test]
fn namespaces() {
    assert_eq!(
        q("urn:r", "RDF"),
        root(r#"<rdf:RDF xmlns:rdf="urn:r" xmlns="urn:d">"#)
    );
    assert_eq!(
        q("urn:d", "RDF"),
        root(r#"<RDF xmlns:rdf="urn:r" xmlns="urn:d">"#)
    );
    // unbound element or attribute prefix
    assert_eq!(None, root("<rdf:RDF>"));
    assert_eq!(None, root("<a x:y='1'>"));
    assert_eq!(q("", "a"), root("<a xml:lang='en'>"));
    // reserved prefixes and empty bindings
    assert_eq!(None, root("<a xmlns:p=''>"));
    assert_eq!(None, root("<a xmlns:xml='urn:x'>"));
    assert_eq!(None, root("<xmlns:a>"));
    assert_eq!(None, root("<a:b:c xmlns:a='urn:a'>"));
}

#[test]
fn prolog_content() {
    let doctype = r#"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.0 Transitional//EN"
        "http://www.w3.org/TR/xhtml1/DTD/xhtml1-transitional.dtd">
<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="en" lang="en">"#;
    assert_eq!(q("http://www.w3.org/1999/xhtml", "html"), root(doctype));

    let subset = "<!DOCTYPE r [ <!ENTITY e 'v>x'> <!-- ] --> <!ELEMENT r ANY> %pe; ]>\n<r a='&e;'>";
    assert_eq!(q("", "r"), root(subset));
    assert_eq!(
        q("", "r"),
        root("<!-- c --><?pi data?><?xml-stylesheet href='a'?>\n<r>")
    );
}

#[test]
fn prolog_errors() {
    // the XML declaration only at the very start
    assert_eq!(None, root("\n<?xml version='1.0'?><a>"));
    assert_eq!(None, root("<?xml version='2.0'?><a>"));
    assert_eq!(None, root("<?xml encoding='UTF-8'?><a>"));
    assert_eq!(None, root("<?xml version='1.0' standalone='maybe'?><a>"));
    // text, bad comments, bad PIs, two DOCTYPEs
    assert_eq!(None, root("hello <a>"));
    assert_eq!(None, root("<!-- a -- b --><a>"));
    assert_eq!(None, root("<?XmL x?><a>"));
    assert_eq!(None, root("<!DOCTYPE a><!DOCTYPE a><a>"));
    assert_eq!(None, root("<![CDATA[x]]><a>"));
    // illegal characters and names
    assert_eq!(None, root("\u{1}<a>"));
    assert_eq!(None, root("<1a>"));
    assert_eq!(None, root("<a b>"));
    assert_eq!(None, root("<a b=c>"));
    assert_eq!(None, root("<a b='<'>"));
    assert_eq!(None, root("<a b='1' b='2'>"));
    assert_eq!(None, root("<a b='1'c='2'>"));
    // references in attribute values
    assert_eq!(q("", "a"), root("<a b='&lt;&#65;&#x42;'>"));
    assert_eq!(None, root("<a b='&nbsp;'>"));
    assert_eq!(None, root("<a b='& x'>"));
    assert_eq!(None, root("<a b='&#0;'>"));
    assert_eq!(
        q("", "a"),
        root("<!DOCTYPE a SYSTEM 'a.dtd'><a b='&nbsp;'>")
    );
    // truncated before the root start tag ends
    assert_eq!(None, root("<?xml version='1.0'?><a b='1"));
    assert_eq!(None, root(""));
    assert_eq!(None, root("   "));
}

#[test]
fn encodings() {
    let mut utf16le = vec![0xFF, 0xFE];
    for u in "<?xml version='1.0' encoding='UTF-16'?><doc xmlns='urn:x'/>".encode_utf16() {
        utf16le.extend_from_slice(&u.to_le_bytes());
    }
    assert_eq!(q("urn:x", "doc"), root(&utf16le));
    // without a BOM, autodetected from "<?"
    let be: Vec<u8> = "<?xml version='1.0'?><d/>"
        .encode_utf16()
        .flat_map(|u| u.to_be_bytes())
        .collect();
    assert_eq!(q("", "d"), root(&be));
    // UTF-8 BOM
    assert_eq!(q("", "d"), root(b"\xEF\xBB\xBF<d/>"));

    // a declared 8-bit encoding decodes high bytes
    let latin1 = b"<?xml version='1.0' encoding='ISO-8859-1'?><!-- caf\xE9 --><r\xE9sum\xE9/>";
    assert_eq!(q("", "r\u{e9}sum\u{e9}"), root(latin1));
    assert_eq!(
        None,
        root("<?xml version='1.0' encoding='no-such-charset'?><a/>")
    );
    // UCS-4 and EBCDIC are not supported
    assert_eq!(None, root(b"\x00\x00\x00<\x00\x00\x00a"));
}

#[test]
fn undecodable_bytes_retry_on_the_first_half() {
    // invalid UTF-8 after the root: never read
    assert_eq!(q("", "a"), root(b"<a>\xFF\xFF"));
    // invalid UTF-8 before the root: halving never yields a whole root
    // start tag before the bad byte, so no root
    let mut data = b"<!-- \xFF -->".to_vec();
    data.extend_from_slice(b"<a>");
    assert_eq!(None, root(&data));
    // ASCII declared: high bytes are undecodable too
    let mut data = b"<?xml version='1.0' encoding='US-ASCII'?><a>".to_vec();
    data.extend_from_slice(&[0xE9; 100]);
    assert_eq!(q("", "a"), root(&data));
}

#[test]
fn reads_a_stream() {
    let x = XmlRootExtractor::new();
    assert_eq!(q("", "a"), x.extract_root_element_from(&b"<a/>"[..]));
    assert_eq!(None, x.extract_root_element_from(&b"<!-- \xFF --><a/>"[..]));
}

#[test]
fn entity_references_in_attributes_are_expanded() {
    let doc = "<!DOCTYPE r [<!ENTITY base \"http://e.org/\"><!ENTITY ns \"&base;n\">]>\
               <x:r xmlns:x=\"&ns;&#x23;\"/>";
    assert_eq!(q("http://e.org/n#", "r"), root(doc));
    // white space in a value becomes spaces
    assert_eq!(q("a b", "r"), root("<r xmlns=\"a\tb\"/>"));
    // an external entity may not appear in an attribute value
    assert_eq!(
        None,
        root("<!DOCTYPE r [<!ENTITY e SYSTEM \"e.xml\">]><r a=\"&e;\"/>")
    );
    // a replacement text with '<' is not allowed there either
    assert_eq!(
        None,
        root("<!DOCTYPE r [<!ENTITY e \"&#60;\">]><r a=\"&e;\"/>")
    );
    // nor is a recursive entity
    assert_eq!(
        None,
        root("<!DOCTYPE r [<!ENTITY e \"&e;\">]><r a=\"&e;\"/>")
    );
}
