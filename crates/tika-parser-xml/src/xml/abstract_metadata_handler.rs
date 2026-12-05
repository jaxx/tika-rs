// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.xml.AbstractMetadataHandler`
//! (package-private in Java).

use tika_core::metadata::Property;

use super::SharedMetadata;

/// The value-adding half of Java's `AbstractMetadataHandler`; the handlers
/// built on it hold one.
#[derive(Debug, Clone)]
pub(crate) struct AbstractMetadataHandler {
    metadata: SharedMetadata,
    property: Property,
    name: String,
}

impl AbstractMetadataHandler {
    /// `AbstractMetadataHandler(metadata, name)`: `name` is a fixed key
    /// (never document-derived), minted as `Property.externalText(name)`.
    pub(crate) fn new(metadata: SharedMetadata, name: &str) -> Self {
        Self::with_property(metadata, Property::external_text(name))
    }

    /// `AbstractMetadataHandler(metadata, property)`.
    pub(crate) fn with_property(metadata: SharedMetadata, property: Property) -> Self {
        let name = property.name().to_string();
        AbstractMetadataHandler {
            metadata,
            property,
            name,
        }
    }

    pub(crate) fn metadata(&self) -> &SharedMetadata {
        &self.metadata
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// `addMetadata(value)`: ignores an empty value; a value already there
    /// is not added again; a different one is appended to a multi-valued
    /// property and replaces a single-valued one's.
    pub(crate) fn add_metadata(&self, value: &str) {
        if value.is_empty() {
            return;
        }
        let mut metadata = self.metadata.borrow_mut();
        if metadata.is_multi_valued(self.name.as_str()) {
            if !metadata
                .get_values(self.name.as_str())
                .iter()
                .any(|v| v == value)
            {
                metadata.add(&self.property, value);
            }
            return;
        }
        let previous = metadata.get(self.name.as_str()).unwrap_or("");
        if previous.is_empty() {
            metadata.set(&self.property, value);
        } else if previous != value {
            if self.property.is_multi_value_permitted() {
                metadata.add(&self.property, value);
            } else {
                metadata.set(&self.property, value);
            }
        }
    }
}
