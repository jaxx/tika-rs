// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.XMPContentHandler`.

use crate::metadata::{Metadata, Property};
use crate::sax::{Attributes, ContentHandler, SafeContentHandler, SaxResult};

const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const XMP: &str = "http://ns.adobe.com/xap/1.0/";

/// `metadata(metadata)`'s schemas, in order. Java's typos are kept: the
/// `xmpRigths` prefix and the `"s "` before the photoshop URI.
const SCHEMAS: [(&str, &str); 14] = [
    ("xmp", XMP),
    ("dc", "http://purl.org/dc/elements/1.1/"),
    ("xmpTPg", "http://ns.adobe.com/xap/1.0/t/pg/"),
    ("xmpRigths", "http://ns.adobe.com/xap/1.0/rights/"),
    ("xmpMM", "http://ns.adobe.com/xap/1.0/mm/"),
    ("xmpidq", "http://ns.adobe.com/xmp/identifier/qual/1.0/"),
    ("xmpBJ", "http://ns.adobe.com/xap/1.0/bj/"),
    ("xmpDM", "http://ns.adobe.com/xmp/1.0/DynamicMedia/"),
    ("pdf", "http://ns.adobe.com/pdf/1.3/"),
    ("photoshop", "s http://ns.adobe.com/photoshop/1.0/"),
    ("crs", "http://ns.adobe.com/camera-raw-settings/1.0/"),
    ("tiff", "http://ns.adobe.com/tiff/1.0/"),
    ("exif", "http://ns.adobe.com/exif/1.0/"),
    ("aux", "http://ns.adobe.com/exif/1.0/aux/"),
];

/// A [`SafeContentHandler`] that writes XMP: the document is an `rdf:RDF`
/// element, with `rdf:Description`s of properties inside.
#[derive(Debug)]
pub struct XmpContentHandler<'a> {
    inner: SafeContentHandler<'a>,
    /// the open description's prefix and namespace
    prefix: Option<String>,
    uri: Option<String>,
}

impl<'a> XmpContentHandler<'a> {
    /// The RDF namespace URI.
    pub const RDF: &'static str = RDF;
    /// The XMP namespace URI.
    pub const XMP: &'static str = XMP;

    pub fn new(handler: impl ContentHandler + 'a) -> Self {
        XmpContentHandler {
            inner: SafeContentHandler::new(handler),
            prefix: None,
            uri: None,
        }
    }

    /// `startDescription(about, prefix, uri)`: maps `prefix` and opens an
    /// `rdf:Description` with that `rdf:about`.
    pub fn start_description(&mut self, about: &str, prefix: &str, uri: &str) -> SaxResult {
        self.prefix = Some(prefix.to_string());
        self.uri = Some(uri.to_string());
        self.inner.start_prefix_mapping(prefix, uri)?;
        let mut attributes = Attributes::new();
        attributes.add_attribute(RDF, "about", "rdf:about", "CDATA", about);
        self.inner
            .start_element(RDF, "Description", "rdf:Description", &attributes)
    }

    /// `endDescription()`.
    pub fn end_description(&mut self) -> SaxResult {
        self.inner
            .end_element(RDF, "Description", "rdf:Description")?;
        // Java passes the prefix even when null
        let prefix = self.prefix.take();
        self.uri = None;
        self.inner
            .end_prefix_mapping(prefix.as_deref().unwrap_or("null"))
    }

    /// `property(name, value)`: an element in the open description's
    /// namespace. Outside a description Java's qName is `"null:name"`
    /// and its namespace `null` (here `""`).
    pub fn property(&mut self, name: &str, value: &str) -> SaxResult {
        let qname = format!("{}:{name}", self.prefix.as_deref().unwrap_or("null"));
        let uri = self.uri.clone().unwrap_or_default();
        self.inner
            .start_element(&uri, name, &qname, &Attributes::new())?;
        self.inner.characters(value)?;
        self.inner.end_element(&uri, name, &qname)
    }

    /// `metadata(metadata)`: a description per schema that has a value,
    /// with its properties in name order.
    pub fn metadata(&mut self, metadata: &Metadata) -> SaxResult {
        for (prefix, uri) in SCHEMAS {
            self.description(metadata, prefix, uri)?;
        }
        Ok(())
    }

    fn description(&mut self, metadata: &Metadata, prefix: &str, uri: &str) -> SaxResult {
        let mut count = 0;
        for property in Property::get_properties(prefix) {
            if let Some(value) = metadata.get(&property) {
                if count == 0 {
                    self.start_description("", prefix, uri)?;
                }
                count += 1;
                // the name after "prefix:"
                let name = &property.name()[prefix.len() + 1..];
                self.property(name, value)?;
            }
        }
        if count > 0 {
            self.end_description()?;
        }
        Ok(())
    }
}

/// Java subclasses `SafeContentHandler`: every event but the document's
/// start and end is its.
impl ContentHandler for XmpContentHandler<'_> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut self.inner)
    }

    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(&self.inner)
    }

    /// Maps `rdf` and `xmp` and opens `rdf:RDF`.
    fn start_document(&mut self) -> SaxResult {
        self.inner.start_document()?;
        self.inner.start_prefix_mapping("rdf", RDF)?;
        self.inner.start_prefix_mapping("xmp", XMP)?;
        self.inner
            .start_element(RDF, "RDF", "rdf:RDF", &Attributes::new())
    }

    /// Closes `rdf:RDF` and unmaps `xmp` and `rdf`.
    fn end_document(&mut self) -> SaxResult {
        self.inner.end_element(RDF, "RDF", "rdf:RDF")?;
        self.inner.end_prefix_mapping("xmp")?;
        self.inner.end_prefix_mapping("rdf")?;
        self.inner.end_document()
    }
}
