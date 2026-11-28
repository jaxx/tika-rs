// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.filter.FieldNameMappingFilter`.

use std::fmt;

use indexmap::IndexMap;

use super::{MetadataFilterBase, base_filter};
use crate::metadata::Metadata;

/// Java `FieldNameMappingFilter.Config`.
#[derive(Debug, Clone)]
pub struct FieldNameMappingFilterConfig {
    pub mappings: IndexMap<String, String>,
    pub exclude_unmapped: bool,
}

impl Default for FieldNameMappingFilterConfig {
    fn default() -> Self {
        FieldNameMappingFilterConfig {
            mappings: IndexMap::new(),
            exclude_unmapped: true,
        }
    }
}

/// Renames fields by the mappings (`from` → `to`, `LinkedHashMap` order).
/// With `excludeUnmapped` (the default) every unmapped field is removed;
/// without it, unmapped fields pass through. Fields are visited in the
/// order of a snapshot of the names, so a field renamed onto a name that
/// comes later in the snapshot is visited again under it, as in Java.
#[derive(Debug, Clone)]
pub struct FieldNameMappingFilter {
    mappings: IndexMap<String, String>,
    exclude_unmapped: bool,
}

impl Default for FieldNameMappingFilter {
    fn default() -> Self {
        Self::from_config(FieldNameMappingFilterConfig::default())
    }
}

impl FieldNameMappingFilter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_config(config: FieldNameMappingFilterConfig) -> Self {
        FieldNameMappingFilter {
            mappings: config.mappings,
            exclude_unmapped: config.exclude_unmapped,
        }
    }

    pub fn set_exclude_unmapped(&mut self, exclude_unmapped: bool) {
        self.exclude_unmapped = exclude_unmapped;
    }

    /// `setMappings`: puts each entry (a known key keeps its place).
    pub fn set_mappings<K: AsRef<str>, V: AsRef<str>>(&mut self, mappings: &[(K, V)]) {
        for (k, v) in mappings {
            self.mappings
                .insert(k.as_ref().to_string(), v.as_ref().to_string());
        }
    }

    /// Java `getMappins` (sic).
    pub fn get_mappings(&self) -> &IndexMap<String, String> {
        &self.mappings
    }
}

impl MetadataFilterBase for FieldNameMappingFilter {
    fn filter_metadata(&self, metadata: &mut Metadata) {
        let names: Vec<String> = metadata.names().map(str::to_string).collect();
        for n in &names {
            if let Some(to) = self.mappings.get(n) {
                let vals = metadata.get_values(n.as_str()).to_vec();
                metadata.remove(n.as_str());
                for val in &vals {
                    // operator-configured, so it may legitimately be a reserved key
                    metadata.add_trusted(to, val.as_str());
                }
            } else if self.exclude_unmapped {
                metadata.remove(n.as_str());
            }
        }
    }
}

base_filter!(
    FieldNameMappingFilter,
    "org.apache.tika.metadata.filter.FieldNameMappingFilter"
);

/// Java `toString`: `FieldNameMappingFilter{mappings={a=b}, excludeUnmapped=true}`.
impl fmt::Display for FieldNameMappingFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mappings: Vec<String> = self
            .mappings
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        write!(
            f,
            "FieldNameMappingFilter{{mappings={{{}}}, excludeUnmapped={}}}",
            mappings.join(", "),
            self.exclude_unmapped
        )
    }
}
