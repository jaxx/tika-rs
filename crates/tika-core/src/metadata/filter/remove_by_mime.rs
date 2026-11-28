// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.filter.RemoveByMimeMetadataFilter`.

use super::{JavaStringSet, MetadataFilter};
use crate::error::TikaError;
use crate::metadata::Metadata;
use crate::metadata::http_headers::CONTENT_TYPE;
use crate::mime::MediaType;
use crate::parser::ParseContext;

/// Java `RemoveByMimeMetadataFilter.Config`.
#[derive(Debug, Clone, Default)]
pub struct RemoveByMimeMetadataFilterConfig {
    pub mimes: Vec<String>,
}

/// Removes from the list every metadata object whose content type's base
/// type is one of the mimes.
#[derive(Debug, Clone, Default)]
pub struct RemoveByMimeMetadataFilter {
    mimes: JavaStringSet,
}

impl RemoveByMimeMetadataFilter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_mimes<I: IntoIterator<Item = S>, S: AsRef<str>>(mimes: I) -> Self {
        RemoveByMimeMetadataFilter {
            mimes: JavaStringSet::from_iter(mimes),
        }
    }

    pub fn from_config(config: RemoveByMimeMetadataFilterConfig) -> Self {
        Self::with_mimes(config.mimes)
    }

    /// `setMimes`: adds to the set.
    pub fn set_mimes<S: AsRef<str>>(&mut self, mimes: &[S]) {
        self.mimes.add_all(mimes);
    }

    /// `getMimes`: in Java `HashSet` order.
    pub fn get_mimes(&self) -> Vec<String> {
        self.mimes.to_list()
    }

    fn should_remove(&self, metadata: &Metadata) -> bool {
        let Some(mime) = metadata.get(&CONTENT_TYPE) else {
            return false;
        };
        let Some(mt) = MediaType::parse(mime) else {
            return false;
        };
        self.mimes.contains(&mt.base_type().to_string())
    }
}

impl MetadataFilter for RemoveByMimeMetadataFilter {
    fn filter(
        &self,
        metadata_list: &mut Vec<Metadata>,
        _context: &ParseContext,
    ) -> Result<(), TikaError> {
        metadata_list.retain(|m| !self.should_remove(m));
        Ok(())
    }

    fn class_name(&self) -> &str {
        "org.apache.tika.metadata.filter.RemoveByMimeMetadataFilter"
    }
}
