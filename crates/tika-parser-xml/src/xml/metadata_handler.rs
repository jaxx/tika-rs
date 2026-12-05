// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.xml.MetadataHandler` (deprecated in
//! Java).

#![allow(deprecated)]

use tika_core::metadata::{Property, ValueType};
use tika_core::sax::{Attributes, ContentHandler, SaxResult};

use super::SharedMetadata;

/// `MetadataHandler`: every attribute value and element text becomes a
/// value of one key, joined with `", "` to what is there.
#[deprecated(note = "deprecated in Java")]
#[derive(Debug)]
pub struct MetadataHandler {
    metadata: SharedMetadata,
    property: Property,
    name: String,
    buffer: String,
}

impl MetadataHandler {
    /// `MetadataHandler(metadata, name)`: a fixed key name, minted as
    /// `Property.externalText(name)`.
    pub fn new(metadata: SharedMetadata, name: &str) -> Self {
        Self::with_property(metadata, Property::external_text(name))
    }

    /// `MetadataHandler(metadata, property)`.
    pub fn with_property(metadata: SharedMetadata, property: Property) -> Self {
        let name = property.name().to_string();
        MetadataHandler {
            metadata,
            property,
            name,
            buffer: String::new(),
        }
    }

    /// `addMetadata(value)`: appended to the value there with `", "`, but
    /// a date replaces it (a joined date would not parse).
    pub fn add_metadata(&self, value: &str) {
        if value.is_empty() {
            return;
        }
        let mut metadata = self.metadata.borrow_mut();
        let joined = match metadata.get(self.name.as_str()) {
            Some(previous)
                if !previous.is_empty()
                    && self.property.primary_property().value_type() != ValueType::Date =>
            {
                format!("{previous}, {value}")
            }
            _ => value.to_string(),
        };
        metadata.set(&self.property, joined.as_str());
    }
}

impl ContentHandler for MetadataHandler {
    fn end_element(&mut self, _uri: &str, _local_name: &str, _q_name: &str) -> SaxResult {
        let value = std::mem::take(&mut self.buffer);
        self.add_metadata(&value);
        Ok(())
    }

    fn start_element(
        &mut self,
        _uri: &str,
        _local_name: &str,
        _q_name: &str,
        atts: &Attributes,
    ) -> SaxResult {
        for i in 0..atts.get_length() {
            self.add_metadata(atts.get_value(i).unwrap_or(""));
        }
        Ok(())
    }

    fn characters(&mut self, ch: &str) -> SaxResult {
        self.buffer.push_str(ch);
        Ok(())
    }
}
