// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.tmx.TMXContentHandler`.

use tika_core::java::java_equals_ignore_case;
use tika_core::java::util::JavaHashMap;
use tika_core::metadata::Property;
use tika_core::sax::{Attributes, ContentHandler, SaxResult, XhtmlContentHandler};

use crate::xml::SharedMetadata;

/// `metadata.add(property, value)` for an attribute that may be missing:
/// Java's `add` of `null` stores nothing on a fresh key.
pub(crate) fn add_attribute_value(metadata: &SharedMetadata, key: &str, value: Option<&str>) {
    // externalTextBag: some keys repeat (several headers or <file>s), and
    // TMX and XLIFF share names, so both mint the same shape
    if let Some(value) = value {
        metadata
            .borrow_mut()
            .add(&Property::external_text_bag(key), value);
    }
}

/// `TMXContentHandler`.
pub(crate) struct TmxContentHandler<'x, 'a, 'm> {
    xhtml: &'x mut XhtmlContentHandler<'a, 'm>,
    metadata: SharedMetadata,
    source_lang: Option<String>,
    /// A Java `HashSet`: its iteration order is the metadata's.
    target_languages: JavaHashMap<()>,
    number_of_tus: i32,
    number_of_tuvs: i32,
    in_segment: bool,
}

impl<'x, 'a, 'm> TmxContentHandler<'x, 'a, 'm> {
    pub(crate) fn new(
        xhtml: &'x mut XhtmlContentHandler<'a, 'm>,
        metadata: SharedMetadata,
    ) -> Self {
        TmxContentHandler {
            xhtml,
            metadata,
            source_lang: None,
            target_languages: JavaHashMap::new(),
            number_of_tus: 0,
            number_of_tuvs: 0,
            in_segment: false,
        }
    }

    /// `extractAttributes(attributes)`: the unit's or variant's TMX
    /// attributes, renamed for XHTML; a language other than the source's
    /// is a target language.
    fn extract_attributes(&mut self, atts: &Attributes) -> Attributes {
        let mut attrs = Attributes::new();
        if let Some(lang) = atts.get_value_by_q_name("xml:lang") {
            attrs.add_attribute("", "lang", "lang", "", lang);
            let is_source = self
                .source_lang
                .as_deref()
                .is_some_and(|source| java_equals_ignore_case(lang, source));
            if !is_source {
                self.target_languages.put(lang, ());
            }
        }
        if let Some(v) = atts.get_value_by_q_name("o-encoding") {
            attrs.add_attribute("", "original-encoding", "original-encoding", "", v);
        }
        for name in [
            "datatype",
            "usagecount",
            "lastusagedate",
            "creationdate",
            "creationid",
            "changedate",
            "changeid",
            "tuid",
            "o-tmf",
        ] {
            if let Some(v) = atts.get_value_by_q_name(name) {
                attrs.add_attribute("", name, name, "", v);
            }
        }
        attrs
    }
}

impl ContentHandler for TmxContentHandler<'_, '_, '_> {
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
        if local_name == "header" {
            let value = |name: &str| atts.get_value_by_q_name(name);
            let metadata = &self.metadata;
            add_attribute_value(metadata, "creation-tool", value("creationtool"));
            add_attribute_value(
                metadata,
                "creation-tool-version",
                value("creationtoolversion"),
            );
            add_attribute_value(metadata, "segment-type", value("segtype"));
            add_attribute_value(metadata, "original-format-type", value("o-tmf"));
            add_attribute_value(metadata, "data-type", value("datatype"));
            self.source_lang = value("srclang").map(str::to_string);
            add_attribute_value(metadata, "source-language", value("srclang"));
            add_attribute_value(metadata, "admin-language", value("adminlang"));
        }
        if local_name == "tu" {
            self.number_of_tus += 1;
            let attrs = self.extract_attributes(atts);
            self.xhtml.start_element_attrs("div", &attrs)?;
        }
        if local_name == "tuv" {
            self.number_of_tuvs += 1;
            let attrs = self.extract_attributes(atts);
            self.xhtml.start_element_attrs("p", &attrs)?;
        }
        if local_name == "seg" {
            self.in_segment = true;
        }
        Ok(())
    }

    fn end_element(&mut self, _uri: &str, local_name: &str, _q_name: &str) -> SaxResult {
        if local_name == "tu" {
            self.xhtml.end_element_named("div")?;
        }
        if local_name == "tuv" {
            self.xhtml.end_element_named("p")?;
        }
        if local_name == "seg" {
            self.in_segment = false;
        }
        Ok(())
    }

    fn characters(&mut self, ch: &str) -> SaxResult {
        if self.in_segment && !ch.is_empty() {
            self.xhtml.characters(ch)?;
        }
        Ok(())
    }

    fn end_document(&mut self) -> SaxResult {
        let mut metadata = self.metadata.borrow_mut();
        let target_language = Property::external_text_bag("target-language");
        for (lang, ()) in self.target_languages.iter() {
            metadata.add(&target_language, lang);
        }
        metadata.set(
            &Property::external_text("tu-count"),
            self.number_of_tus.to_string().as_str(),
        );
        metadata.set(
            &Property::external_text("tuv-count"),
            self.number_of_tuvs.to_string().as_str(),
        );
        Ok(())
    }
}
