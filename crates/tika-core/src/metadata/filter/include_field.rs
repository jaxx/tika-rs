// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.filter.IncludeFieldMetadataFilter`.

use super::{JavaStringSet, MetadataFilterBase, base_filter};
use crate::metadata::Metadata;

/// Java `IncludeFieldMetadataFilter.Config`.
#[derive(Debug, Clone, Default)]
pub struct IncludeFieldMetadataFilterConfig {
    pub include: Vec<String>,
}

/// Keeps only the listed fields (an empty set removes every field).
#[derive(Debug, Clone, Default)]
pub struct IncludeFieldMetadataFilter {
    include_set: JavaStringSet,
}

impl IncludeFieldMetadataFilter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_include<I: IntoIterator<Item = S>, S: AsRef<str>>(fields: I) -> Self {
        IncludeFieldMetadataFilter {
            include_set: JavaStringSet::from_iter(fields),
        }
    }

    pub fn from_config(config: IncludeFieldMetadataFilterConfig) -> Self {
        Self::with_include(config.include)
    }

    /// `setInclude`: adds to the set.
    pub fn set_include<S: AsRef<str>>(&mut self, include: &[S]) {
        self.include_set.add_all(include);
    }

    /// `getInclude`: in Java `HashSet` order.
    pub fn get_include(&self) -> Vec<String> {
        self.include_set.to_list()
    }
}

impl MetadataFilterBase for IncludeFieldMetadataFilter {
    fn filter_metadata(&self, metadata: &mut Metadata) {
        let names: Vec<String> = metadata.names().map(str::to_string).collect();
        for n in &names {
            if !self.include_set.contains(n) {
                metadata.remove(n.as_str());
            }
        }
    }
}

base_filter!(
    IncludeFieldMetadataFilter,
    "org.apache.tika.metadata.filter.IncludeFieldMetadataFilter"
);
