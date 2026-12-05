// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.xml.ElementMetadataHandler`.

use tika_core::java::java_trim;
use tika_core::metadata::Property;
use tika_core::sax::{Attributes, ContentHandler, SaxResult};

use super::{AbstractMetadataHandler, SharedMetadata};

const LOCAL_NAME_RDF_BAG: &str = "Bag";
const LOCAL_NAME_RDF_LI: &str = "li";
const URI_RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";

/// `ElementMetadataHandler`: the text of the elements with a given
/// namespace and local name becomes a metadata value. RDF bags inside the
/// element (`rdf:Bag/rdf:li`) give one value per item.
#[derive(Debug)]
pub struct ElementMetadataHandler {
    base: AbstractMetadataHandler,
    uri: String,
    local_name: String,
    allow_duplicate_values: bool,
    allow_empty_values: bool,
    /// Characters inside a bag's `li`.
    buffer_bagged: String,
    /// Characters inside the element.
    buffer_bagless: String,
    /// Set by the `Property` constructors only.
    target_property: Option<Property>,
    /// Whether the value was found outside a bag.
    is_bagless: bool,
    match_level: i32,
    parent_match_level: i32,
}

impl ElementMetadataHandler {
    /// `ElementMetadataHandler(uri, localName, metadata, name)`: a fixed
    /// key name.
    pub fn new(uri: &str, local_name: &str, metadata: SharedMetadata, name: &str) -> Self {
        Self::with_flags(uri, local_name, metadata, name, false, false)
    }

    /// `ElementMetadataHandler(uri, localName, metadata, name,
    /// allowDuplicateValues, allowEmptyValues)`.
    pub fn with_flags(
        uri: &str,
        local_name: &str,
        metadata: SharedMetadata,
        name: &str,
        allow_duplicate_values: bool,
        allow_empty_values: bool,
    ) -> Self {
        Self::build(
            AbstractMetadataHandler::new(metadata, name),
            None,
            uri,
            local_name,
            allow_duplicate_values,
            allow_empty_values,
        )
    }

    /// `ElementMetadataHandler(uri, localName, metadata, targetProperty)`.
    pub fn with_property(
        uri: &str,
        local_name: &str,
        metadata: SharedMetadata,
        target_property: Property,
    ) -> Self {
        Self::with_property_flags(uri, local_name, metadata, target_property, false, false)
    }

    /// `ElementMetadataHandler(uri, localName, metadata, targetProperty,
    /// allowDuplicateValues, allowEmptyValues)`.
    pub fn with_property_flags(
        uri: &str,
        local_name: &str,
        metadata: SharedMetadata,
        target_property: Property,
        allow_duplicate_values: bool,
        allow_empty_values: bool,
    ) -> Self {
        Self::build(
            AbstractMetadataHandler::with_property(metadata, target_property.clone()),
            Some(target_property),
            uri,
            local_name,
            allow_duplicate_values,
            allow_empty_values,
        )
    }

    fn build(
        base: AbstractMetadataHandler,
        target_property: Option<Property>,
        uri: &str,
        local_name: &str,
        allow_duplicate_values: bool,
        allow_empty_values: bool,
    ) -> Self {
        ElementMetadataHandler {
            base,
            uri: uri.to_string(),
            local_name: local_name.to_string(),
            allow_duplicate_values,
            allow_empty_values,
            buffer_bagged: String::new(),
            buffer_bagless: String::new(),
            target_property,
            is_bagless: true,
            match_level: 0,
            parent_match_level: 0,
        }
    }

    /// `isMatchingParentElement(uri, localName)`.
    fn is_matching_parent_element(&self, uri: &str, local_name: &str) -> bool {
        uri == self.uri && local_name == self.local_name
    }

    /// `isMatchingElement(uri, localName)`: the element itself, or a bag
    /// or bag item inside it.
    fn is_matching_element(&self, uri: &str, local_name: &str) -> bool {
        (uri == self.uri && local_name == self.local_name)
            || (self.parent_match_level > 0
                && uri == URI_RDF
                && (local_name == LOCAL_NAME_RDF_BAG || local_name == LOCAL_NAME_RDF_LI))
    }

    /// `addMetadata(value)`: a multi-valued target property gets each new
    /// value (repeats and empties as configured); otherwise
    /// `AbstractMetadataHandler`'s rules.
    fn add_metadata(&self, value: &str) {
        let Some(target) = self
            .target_property
            .as_ref()
            .filter(|p| p.is_multi_value_permitted())
        else {
            self.base.add_metadata(value);
            return;
        };
        if value.is_empty() && !self.allow_empty_values {
            return;
        }
        let mut metadata = self.base.metadata().borrow_mut();
        let seen = metadata
            .get_values(self.base.name())
            .iter()
            .any(|v| v == value);
        if !seen || self.allow_duplicate_values {
            metadata.add(target, value);
        }
    }
}

impl ContentHandler for ElementMetadataHandler {
    fn start_element(
        &mut self,
        uri: &str,
        local_name: &str,
        _q_name: &str,
        _atts: &Attributes,
    ) -> SaxResult {
        if self.is_matching_element(uri, local_name) {
            self.match_level += 1;
        }
        if self.is_matching_parent_element(uri, local_name) {
            self.parent_match_level += 1;
        }
        Ok(())
    }

    fn end_element(&mut self, uri: &str, local_name: &str, _q_name: &str) -> SaxResult {
        if self.is_matching_parent_element(uri, local_name) {
            self.parent_match_level -= 1;
        }
        if self.is_matching_element(uri, local_name) {
            self.match_level -= 1;
            if self.match_level == 2 {
                // the end of a bag's li: its value
                let value = std::mem::take(&mut self.buffer_bagged);
                self.add_metadata(java_trim(&value));
                self.is_bagless = false;
            }
            if self.match_level == 0 && self.is_bagless {
                if !self.buffer_bagless.is_empty()
                    && !self.buffer_bagless.contains(LOCAL_NAME_RDF_BAG)
                {
                    // the end of a plain element: its text
                    let value = std::mem::take(&mut self.buffer_bagless);
                    self.add_metadata(java_trim(&value));
                }
                self.is_bagless = true;
            }
        }
        Ok(())
    }

    fn characters(&mut self, ch: &str) -> SaxResult {
        // both buffers: whether this is inside a bag is known at the end
        if self.parent_match_level > 0 && self.match_level > 2 {
            self.buffer_bagged.push_str(ch);
        }
        if self.parent_match_level > 0 && self.match_level > 0 {
            self.buffer_bagless.push_str(ch);
        }
        Ok(())
    }

    fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
        self.characters(ch)
    }
}
