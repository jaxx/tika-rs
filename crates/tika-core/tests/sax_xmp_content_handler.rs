// SPDX-License-Identifier: Apache-2.0

//! `XMPContentHandler` (no Java test class): output checked against Tika
//! in Docker (`tools/golden/dist/tika-app.jar`).

use tika_core::metadata::{Metadata, dublin_core, tiff, xmp};
use tika_core::sax::{ContentHandler, ToXmlContentHandler, XmpContentHandler};

#[test]
fn metadata_and_description_match_java() {
    let mut m = Metadata::new();
    m.set(&dublin_core::TITLE, "T\u{1}itle");
    m.add(&dublin_core::CREATOR, "A");
    m.add(&dublin_core::CREATOR, "B");
    m.set(&dublin_core::DESCRIPTION, "D & <x>");
    m.set(&xmp::CREATOR_TOOL, "Tool");
    m.set(&tiff::IMAGE_WIDTH, "10");

    let mut out = ToXmlContentHandler::new();
    {
        let mut x = XmpContentHandler::new(&mut out);
        x.start_document().unwrap();
        x.metadata(&m).unwrap();
        x.start_description("about:x", "my", "urn:my").unwrap();
        x.property("p", "v").unwrap();
        x.end_description().unwrap();
        x.end_document().unwrap();
    }
    let java = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:xmp="http://ns.adobe.com/xap/1.0/"><rdf:Description rdf:about=""><xmp:CreatorTool>Tool</xmp:CreatorTool></rdf:Description><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:creator>A</dc:creator><dc:description>D &amp; &lt;x&gt;</dc:description><dc:title>T�itle</dc:title></rdf:Description><rdf:Description rdf:about="" xmlns:tiff="http://ns.adobe.com/tiff/1.0/"><tiff:ImageWidth>10</tiff:ImageWidth></rdf:Description><rdf:Description rdf:about="about:x" xmlns:my="urn:my"><my:p>v</my:p></rdf:Description></rdf:RDF>"#;
    assert_eq!(java, out.as_string());
}

#[test]
fn namespaces() {
    assert_eq!(
        "http://www.w3.org/1999/02/22-rdf-syntax-ns#",
        XmpContentHandler::RDF
    );
    assert_eq!("http://ns.adobe.com/xap/1.0/", XmpContentHandler::XMP);
}
