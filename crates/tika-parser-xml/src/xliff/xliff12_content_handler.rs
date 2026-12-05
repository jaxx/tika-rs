// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.xliff.XLIFF12ContentHandler`.

use tika_core::metadata::Property;
use tika_core::sax::{Attributes, ContentHandler, SaxResult, XhtmlContentHandler};

use crate::tmx::add_attribute_value;
use crate::xml::SharedMetadata;

/// `XLIFF12ContentHandler`.
pub(crate) struct Xliff12ContentHandler<'x, 'a, 'm> {
    xhtml: &'x mut XhtmlContentHandler<'a, 'm>,
    metadata: SharedMetadata,
    number_of_files: i32,
    number_of_tus: i32,
    in_trans_unit: bool,
}

impl<'x, 'a, 'm> Xliff12ContentHandler<'x, 'a, 'm> {
    pub(crate) fn new(
        xhtml: &'x mut XhtmlContentHandler<'a, 'm>,
        metadata: SharedMetadata,
    ) -> Self {
        Xliff12ContentHandler {
            xhtml,
            metadata,
            number_of_files: 0,
            number_of_tus: 0,
            in_trans_unit: false,
        }
    }
}

/// `extractAttributes(attributes)`: `xml:lang` as `lang`.
fn extract_attributes(atts: &Attributes) -> Attributes {
    let mut attrs = Attributes::new();
    if let Some(lang) = atts.get_value_by_q_name("xml:lang") {
        attrs.add_attribute("", "lang", "lang", "", lang);
    }
    attrs
}

impl ContentHandler for Xliff12ContentHandler<'_, '_, '_> {
    fn start_document(&mut self) -> SaxResult {
        self.xhtml.start_document()
    }

    fn start_element(
        &mut self,
        _uri: &str,
        local_name: &str,
        _q_name: &str,
        atts: &Attributes,
    ) -> SaxResult {
        if local_name == "file" {
            self.number_of_files += 1;
            // as Java: "original" gets the source language, not the
            // original file name
            add_attribute_value(
                &self.metadata,
                "original",
                atts.get_value_by_q_name("source-language"),
            );
            self.xhtml.start_element_named("div")?;
            self.xhtml.start_element_named("h1")?;
            self.xhtml
                .characters_str(atts.get_value_by_q_name("original"))?;
            self.xhtml.end_element_named("h1")?;
            // the file's source (mandatory) and target (optional) languages
            add_attribute_value(
                &self.metadata,
                "source-language",
                atts.get_value_by_q_name("source-language"),
            );
            if let Some(target) = atts.get_value_by_q_name("target-language") {
                add_attribute_value(&self.metadata, "target-language", Some(target));
            }
        }
        if local_name == "trans-unit" {
            self.number_of_tus += 1;
            self.in_trans_unit = true;
            self.xhtml.start_element_attrs("div", atts)?;
        }
        if local_name == "source" || local_name == "target" {
            self.xhtml
                .start_element_attrs("p", &extract_attributes(atts))?;
        }
        Ok(())
    }

    fn end_element(&mut self, _uri: &str, local_name: &str, _q_name: &str) -> SaxResult {
        if local_name == "file" {
            self.xhtml.end_element_named("div")?;
        }
        if local_name == "trans-unit" {
            self.in_trans_unit = false;
            self.xhtml.end_element_named("div")?;
        }
        if local_name == "source" || local_name == "target" {
            self.xhtml.end_element_named("p")?;
        }
        Ok(())
    }

    fn characters(&mut self, ch: &str) -> SaxResult {
        if self.in_trans_unit && !ch.is_empty() {
            self.xhtml.characters(ch)?;
        }
        Ok(())
    }

    fn end_document(&mut self) -> SaxResult {
        let mut metadata = self.metadata.borrow_mut();
        metadata.set(
            &Property::external_text("file-count"),
            self.number_of_files.to_string().as_str(),
        );
        metadata.set(
            &Property::external_text("tu-count"),
            self.number_of_tus.to_string().as_str(),
        );
        Ok(())
    }
}
