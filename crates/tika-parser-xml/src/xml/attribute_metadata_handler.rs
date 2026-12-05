// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.xml.AttributeMetadataHandler`.

use tika_core::java::java_trim;
use tika_core::metadata::Property;
use tika_core::sax::{Attributes, ContentHandler, SaxResult};

use super::{AbstractMetadataHandler, SharedMetadata};

/// `AttributeMetadataHandler`: the value of the attributes with a given
/// namespace and local name, on any element, becomes a metadata value.
#[derive(Debug)]
pub struct AttributeMetadataHandler {
    base: AbstractMetadataHandler,
    uri: String,
    local_name: String,
}

impl AttributeMetadataHandler {
    /// `AttributeMetadataHandler(uri, localName, metadata, name)`: a fixed
    /// key name.
    pub fn new(uri: &str, local_name: &str, metadata: SharedMetadata, name: &str) -> Self {
        AttributeMetadataHandler {
            base: AbstractMetadataHandler::new(metadata, name),
            uri: uri.to_string(),
            local_name: local_name.to_string(),
        }
    }

    /// `AttributeMetadataHandler(uri, localName, metadata, property)`.
    pub fn with_property(
        uri: &str,
        local_name: &str,
        metadata: SharedMetadata,
        property: Property,
    ) -> Self {
        AttributeMetadataHandler {
            base: AbstractMetadataHandler::with_property(metadata, property),
            uri: uri.to_string(),
            local_name: local_name.to_string(),
        }
    }
}

impl ContentHandler for AttributeMetadataHandler {
    fn start_element(
        &mut self,
        _uri: &str,
        _local_name: &str,
        _q_name: &str,
        atts: &Attributes,
    ) -> SaxResult {
        for i in 0..atts.get_length() {
            if atts.get_uri(i) == Some(self.uri.as_str())
                && atts.get_local_name(i) == Some(self.local_name.as_str())
            {
                self.base
                    .add_metadata(java_trim(atts.get_value(i).unwrap_or("")));
            }
        }
        Ok(())
    }
}
