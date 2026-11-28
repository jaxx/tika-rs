// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.filter.ClearByAttachmentTypeMetadataFilter`.

use super::{JavaStringSet, MetadataFilterBase, base_filter};
use crate::error::TikaError;
use crate::metadata::Metadata;
use crate::metadata::tika_core_properties::{EMBEDDED_RESOURCE_TYPE, EmbeddedResourceType};

/// Java `ClearByAttachmentTypeMetadataFilter.Config`.
#[derive(Debug, Clone, Default)]
pub struct ClearByAttachmentTypeMetadataFilterConfig {
    pub types: Vec<String>,
}

/// Clears the whole metadata object when its embedded resource type is one
/// of the types (the object stays in the list, empty).
#[derive(Debug, Clone, Default)]
pub struct ClearByAttachmentTypeMetadataFilter {
    types: JavaStringSet,
}

impl ClearByAttachmentTypeMetadataFilter {
    pub fn new() -> Self {
        Self::default()
    }

    /// `ClearByAttachmentTypeMetadataFilter(Set<String>)`: not validated.
    pub fn with_types<I: IntoIterator<Item = S>, S: AsRef<str>>(types: I) -> Self {
        ClearByAttachmentTypeMetadataFilter {
            types: JavaStringSet::from_iter(types),
        }
    }

    /// `ClearByAttachmentTypeMetadataFilter(Config)`: validated.
    pub fn from_config(
        config: ClearByAttachmentTypeMetadataFilterConfig,
    ) -> Result<Self, TikaError> {
        let mut filter = Self::new();
        filter.set_types(&config.types)?;
        Ok(filter)
    }

    /// `setTypes`: adds the types, each an `EmbeddedResourceType` name
    /// (case-sensitive); an unknown one fails before any is added.
    pub fn set_types<S: AsRef<str>>(&mut self, types: &[S]) -> Result<(), TikaError> {
        for t in types {
            let t = t.as_ref();
            if EmbeddedResourceType::value_of(t).is_none() {
                let known: Vec<String> = EmbeddedResourceType::ALL
                    .iter()
                    .map(|x| x.to_string())
                    .collect();
                return Err(TikaError::config(format!(
                    "I'm sorry. I regret I don't recognise {t}. I do recognize the following \
                     (case-sensitive):{}",
                    known.join(", ")
                )));
            }
        }
        self.types.add_all(types);
        Ok(())
    }

    /// `getTypes`: in Java `HashSet` order.
    pub fn get_types(&self) -> Vec<String> {
        self.types.to_list()
    }
}

impl MetadataFilterBase for ClearByAttachmentTypeMetadataFilter {
    fn filter_metadata(&self, metadata: &mut Metadata) {
        let Some(t) = metadata.get(&EMBEDDED_RESOURCE_TYPE) else {
            return;
        };
        if !self.types.contains(t) {
            return;
        }
        let names: Vec<String> = metadata.names().map(str::to_string).collect();
        for n in &names {
            metadata.remove(n.as_str());
        }
    }
}

base_filter!(
    ClearByAttachmentTypeMetadataFilter,
    "org.apache.tika.metadata.filter.ClearByAttachmentTypeMetadataFilter"
);
