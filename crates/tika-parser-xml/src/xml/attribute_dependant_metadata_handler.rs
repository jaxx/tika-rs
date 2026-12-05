// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.xml.AttributeDependantMetadataHandler`.

use tika_core::metadata::KeyPrefix;
use tika_core::sax::{Attributes, ContentHandler, SaxResult};

use super::SharedMetadata;

/// `AttributeDependantMetadataHandler`: element text becomes a metadata
/// value whose key is the value of an attribute (`name="..."`), under a
/// declared key prefix.
#[derive(Debug)]
pub struct AttributeDependantMetadataHandler {
    metadata: SharedMetadata,
    name_holding_attribute: String,
    name_prefix: KeyPrefix,
    buffer: String,
    name: Option<String>,
}

impl AttributeDependantMetadataHandler {
    /// `AttributeDependantMetadataHandler(metadata, nameHoldingAttribute,
    /// namePrefix)`.
    pub fn new(
        metadata: SharedMetadata,
        name_holding_attribute: &str,
        name_prefix: KeyPrefix,
    ) -> Self {
        AttributeDependantMetadataHandler {
            metadata,
            name_holding_attribute: name_holding_attribute.to_string(),
            name_prefix,
            buffer: String::new(),
            name: None,
        }
    }

    /// `addMetadata(value)`: nothing before an element named the key; a
    /// repeated name accumulates values.
    pub fn add_metadata(&self, value: &str) {
        let Some(name) = &self.name else {
            return;
        };
        if !value.is_empty() {
            self.metadata
                .borrow_mut()
                .add_prefixed(&self.name_prefix, name, value);
        }
    }
}

impl ContentHandler for AttributeDependantMetadataHandler {
    fn end_element(&mut self, _uri: &str, _local_name: &str, _q_name: &str) -> SaxResult {
        let value = std::mem::take(&mut self.buffer);
        self.add_metadata(&value);
        Ok(())
    }

    /// The name attribute, by qualified name; every other attribute is
    /// ignored.
    fn start_element(
        &mut self,
        _uri: &str,
        _local_name: &str,
        _q_name: &str,
        atts: &Attributes,
    ) -> SaxResult {
        if let Some(raw_name) = atts.get_value_by_q_name(&self.name_holding_attribute) {
            self.name = Some(raw_name.to_string());
        }
        Ok(())
    }

    fn characters(&mut self, ch: &str) -> SaxResult {
        self.buffer.push_str(ch);
        Ok(())
    }
}
