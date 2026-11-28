// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.filter`: filters that rewrite the
//! metadata list of a parse (one entry per document) in place.
//!
//! Java's abstract `MetadataFilter` is the [`MetadataFilter`] trait: its
//! final `filter(list, context)` and the protected `doFilter` it delegates
//! to are one method. `MetadataFilterBase` (a filter applied to each
//! metadata object on its own) is the [`MetadataFilterBase`] trait; such a
//! filter's `MetadataFilter::filter` calls it for every entry.

use std::fmt;
use std::io;
use std::sync::{Arc, Mutex};

use crate::error::TikaError;
use crate::metadata::Metadata;
use crate::parser::ParseContext;
use crate::utils::service_loader_utils::sort_loaded_classes;

mod capture_group;
mod clear_by_attachment_type;
mod date_normalizing;
mod exclude_field;
mod field_name_mapping;
mod geo_point;
mod include_field;
mod legacy_key_migration;
mod remove_by_mime;

pub use capture_group::{CaptureGroupMetadataFilter, CaptureGroupMetadataFilterConfig};
pub use clear_by_attachment_type::{
    ClearByAttachmentTypeMetadataFilter, ClearByAttachmentTypeMetadataFilterConfig,
};
pub use date_normalizing::{DateNormalizingMetadataFilter, DateNormalizingMetadataFilterConfig};
pub use exclude_field::{ExcludeFieldMetadataFilter, ExcludeFieldMetadataFilterConfig};
pub use field_name_mapping::{FieldNameMappingFilter, FieldNameMappingFilterConfig};
pub use geo_point::{GeoPointMetadataFilter, GeoPointMetadataFilterConfig};
pub use include_field::{IncludeFieldMetadataFilter, IncludeFieldMetadataFilterConfig};
pub use legacy_key_migration::{
    DEFAULT_TABLE, Direction, LegacyKeyMigrationFilter, LegacyKeyMigrationFilterConfig,
};
pub use remove_by_mime::{RemoveByMimeMetadataFilter, RemoveByMimeMetadataFilterConfig};

/// Java `MetadataFilter`: filters the metadata list in place. The list and
/// the metadata objects in it may be changed (entries removed, too).
pub trait MetadataFilter: Send + Sync + fmt::Debug {
    /// `filter(metadataList, parseContext)` (Java's `doFilter`).
    fn filter(
        &self,
        metadata_list: &mut Vec<Metadata>,
        context: &ParseContext,
    ) -> Result<(), TikaError>;

    /// `filter(metadataList)`: with an empty context.
    fn filter_list(&self, metadata_list: &mut Vec<Metadata>) -> Result<(), TikaError> {
        self.filter(metadata_list, &ParseContext::new())
    }

    /// `close()`: releases what the filter holds; a no-op by default.
    fn close(&self) -> io::Result<()> {
        Ok(())
    }

    /// The Java class name, for `ServiceLoaderUtils.sortLoadedClasses`
    /// and `toString`.
    fn class_name(&self) -> &str;
}

/// Java `MetadataFilterBase`: a context-free filter of one metadata
/// object at a time.
pub trait MetadataFilterBase {
    /// The protected `filter(Metadata)`.
    fn filter_metadata(&self, metadata: &mut Metadata);
}

/// `MetadataFilterBase.doFilter`: each entry in turn.
pub fn filter_each(filter: &impl MetadataFilterBase, metadata_list: &mut [Metadata]) {
    for m in metadata_list {
        filter.filter_metadata(m);
    }
}

/// `impl MetadataFilter` for a [`MetadataFilterBase`] type.
macro_rules! base_filter {
    ($t:ty, $class:literal) => {
        impl $crate::metadata::filter::MetadataFilter for $t {
            fn filter(
                &self,
                metadata_list: &mut Vec<$crate::metadata::Metadata>,
                _context: &$crate::parser::ParseContext,
            ) -> Result<(), $crate::error::TikaError> {
                $crate::metadata::filter::filter_each(self, metadata_list);
                Ok(())
            }

            fn class_name(&self) -> &str {
                $class
            }
        }
    };
}
use base_filter;

/// Java `NoOpFilter`: leaves the metadata untouched.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoOpFilter;

impl NoOpFilter {
    /// `NOOP_FILTER`.
    pub const NOOP_FILTER: NoOpFilter = NoOpFilter;
}

impl MetadataFilter for NoOpFilter {
    fn filter(&self, _list: &mut Vec<Metadata>, _context: &ParseContext) -> Result<(), TikaError> {
        Ok(())
    }

    fn class_name(&self) -> &str {
        "org.apache.tika.metadata.filter.NoOpFilter"
    }
}

/// Java `CompositeMetadataFilter`: its filters in order.
#[derive(Debug, Default)]
pub struct CompositeMetadataFilter {
    filters: Mutex<Vec<Arc<dyn MetadataFilter>>>,
}

impl CompositeMetadataFilter {
    /// The no-arg constructor: no filters.
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_filters(filters: Vec<Arc<dyn MetadataFilter>>) -> Self {
        CompositeMetadataFilter {
            filters: Mutex::new(filters),
        }
    }

    /// `setFilters`: replaces the list.
    pub fn set_filters(&self, filters: Vec<Arc<dyn MetadataFilter>>) {
        *self.filters.lock().unwrap() = filters;
    }

    /// `getFilters` (a copy of the list; Java returns the live list).
    pub fn get_filters(&self) -> Vec<Arc<dyn MetadataFilter>> {
        self.filters.lock().unwrap().clone()
    }
}

impl MetadataFilter for CompositeMetadataFilter {
    fn filter(
        &self,
        metadata_list: &mut Vec<Metadata>,
        context: &ParseContext,
    ) -> Result<(), TikaError> {
        for filter in self.get_filters() {
            filter.filter(metadata_list, context)?;
        }
        Ok(())
    }

    /// Closes each filter; the first failure stops it, as Java's loop.
    fn close(&self) -> io::Result<()> {
        for filter in self.get_filters() {
            filter.close()?;
        }
        Ok(())
    }

    fn class_name(&self) -> &str {
        "org.apache.tika.metadata.filter.CompositeMetadataFilter"
    }
}

/// Java `toString`, `CompositeMetadataListFilter{filters=[...]}` (sic). An
/// element is shown by its class name: Java prints its own `toString`,
/// which for most filters is `Object`'s `class@hash`.
impl fmt::Display for CompositeMetadataFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<String> = self
            .get_filters()
            .iter()
            .map(|x| x.class_name().to_string())
            .collect();
        write!(
            f,
            "CompositeMetadataListFilter{{filters=[{}]}}",
            names.join(", ")
        )
    }
}

/// Java `DefaultMetadataFilter`: a composite of the service-loaded filters,
/// sorted by `ServiceLoaderUtils.sortLoadedClasses`.
#[derive(Debug)]
pub struct DefaultMetadataFilter(CompositeMetadataFilter);

impl DefaultMetadataFilter {
    /// The no-arg constructor: what tika-core's own
    /// `META-INF/services` registers (`NoOpFilter`).
    pub fn new() -> Self {
        Self::from_service_providers(vec![Arc::new(NoOpFilter)])
    }

    /// `DefaultMetadataFilter(ServiceLoader)`: the filters Java's
    /// `ServiceLoader` would find, passed in and sorted.
    pub fn from_service_providers(mut found: Vec<Arc<dyn MetadataFilter>>) -> Self {
        sort_loaded_classes(&mut found, |f| f.class_name());
        DefaultMetadataFilter(CompositeMetadataFilter::with_filters(found))
    }

    /// `DefaultMetadataFilter(List)`: as given, not sorted.
    pub fn with_filters(filters: Vec<Arc<dyn MetadataFilter>>) -> Self {
        DefaultMetadataFilter(CompositeMetadataFilter::with_filters(filters))
    }

    /// The composite (Java's superclass).
    pub fn composite(&self) -> &CompositeMetadataFilter {
        &self.0
    }

    pub fn get_filters(&self) -> Vec<Arc<dyn MetadataFilter>> {
        self.0.get_filters()
    }
}

impl Default for DefaultMetadataFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl MetadataFilter for DefaultMetadataFilter {
    fn filter(
        &self,
        metadata_list: &mut Vec<Metadata>,
        context: &ParseContext,
    ) -> Result<(), TikaError> {
        self.0.filter(metadata_list, context)
    }

    fn close(&self) -> io::Result<()> {
        self.0.close()
    }

    fn class_name(&self) -> &str {
        "org.apache.tika.metadata.filter.DefaultMetadataFilter"
    }
}

impl fmt::Display for DefaultMetadataFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A Java `HashSet<String>`: membership, plus its iteration order for
/// the getters that copy it into a list.
#[derive(Debug, Clone, Default)]
pub(crate) struct JavaStringSet(crate::java::util::JavaHashMap<()>);

impl JavaStringSet {
    pub(crate) fn from_iter<I: IntoIterator<Item = S>, S: AsRef<str>>(items: I) -> Self {
        let mut set = JavaStringSet::default();
        set.add_all(items);
        set
    }

    pub(crate) fn add_all<I: IntoIterator<Item = S>, S: AsRef<str>>(&mut self, items: I) {
        for s in items {
            self.0.put(s.as_ref(), ());
        }
    }

    pub(crate) fn contains(&self, s: &str) -> bool {
        self.0.get(s).is_some()
    }

    /// `new ArrayList<>(set)`.
    pub(crate) fn to_list(&self) -> Vec<String> {
        self.0.iter().map(|(k, _)| k.to_string()).collect()
    }
}
