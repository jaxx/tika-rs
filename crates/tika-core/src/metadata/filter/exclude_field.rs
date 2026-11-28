// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.filter.ExcludeFieldMetadataFilter`.

use super::{JavaStringSet, MetadataFilterBase, base_filter};
use crate::metadata::Metadata;

/// Java `ExcludeFieldMetadataFilter.Config`.
#[derive(Debug, Clone, Default)]
pub struct ExcludeFieldMetadataFilterConfig {
    pub exclude: Vec<String>,
}

/// Removes the listed fields.
#[derive(Debug, Clone, Default)]
pub struct ExcludeFieldMetadataFilter {
    exclude_set: JavaStringSet,
}

impl ExcludeFieldMetadataFilter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_exclude<I: IntoIterator<Item = S>, S: AsRef<str>>(exclude: I) -> Self {
        ExcludeFieldMetadataFilter {
            exclude_set: JavaStringSet::from_iter(exclude),
        }
    }

    pub fn from_config(config: ExcludeFieldMetadataFilterConfig) -> Self {
        Self::with_exclude(config.exclude)
    }

    /// `setExclude`: adds to the set.
    pub fn set_exclude<S: AsRef<str>>(&mut self, exclude: &[S]) {
        self.exclude_set.add_all(exclude);
    }

    /// `getExclude`: in Java `HashSet` order.
    pub fn get_exclude(&self) -> Vec<String> {
        self.exclude_set.to_list()
    }
}

impl MetadataFilterBase for ExcludeFieldMetadataFilter {
    fn filter_metadata(&self, metadata: &mut Metadata) {
        for field in self.exclude_set.to_list() {
            metadata.remove(field.as_str());
        }
    }
}

base_filter!(
    ExcludeFieldMetadataFilter,
    "org.apache.tika.metadata.filter.ExcludeFieldMetadataFilter"
);
