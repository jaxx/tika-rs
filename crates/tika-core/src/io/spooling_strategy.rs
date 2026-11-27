// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io.SpoolingStrategy`.

use std::collections::HashSet;
use std::sync::{Arc, LazyLock};

use crate::io::TikaInputStream;
use crate::metadata::Metadata;
use crate::mime::{MediaType, MediaTypeRegistry};

static DEFAULT_SPOOL_TYPES: LazyLock<HashSet<MediaType>> = LazyLock::new(|| {
    ["zip", "x-tika-msoffice", "x-bplist", "pdf"]
        .into_iter()
        .map(|s| MediaType::application(s).expect("valid subtype"))
        .collect()
});

/// Decides whether a stream should be spooled to a temp file before a
/// parser of `media_type` runs (formats that need random access).
#[derive(Debug, Clone)]
pub struct SpoolingStrategy {
    spool_types: HashSet<MediaType>,
    media_type_registry: Option<Arc<MediaTypeRegistry>>,
}

impl Default for SpoolingStrategy {
    fn default() -> Self {
        SpoolingStrategy {
            spool_types: DEFAULT_SPOOL_TYPES.clone(),
            media_type_registry: None,
        }
    }
}

impl SpoolingStrategy {
    pub fn new() -> Self {
        Self::default()
    }

    /// `false` when a file already holds the content; otherwise whether the
    /// type (or its base type, or with a registry any supertype) is a spool
    /// type. `metadata` is unused (as in Java).
    pub fn should_spool(
        &self,
        tis: Option<&TikaInputStream>,
        _metadata: &Metadata,
        media_type: Option<&MediaType>,
    ) -> bool {
        if tis.is_some_and(TikaInputStream::has_file) {
            return false;
        }
        self.matches_spool_type(media_type)
    }

    fn matches_spool_type(&self, media_type: Option<&MediaType>) -> bool {
        let Some(t) = media_type else {
            return false;
        };
        if self.spool_types.contains(t) || self.spool_types.contains(&t.base_type()) {
            return true;
        }
        self.media_type_registry.as_ref().is_some_and(|r| {
            self.spool_types
                .iter()
                .any(|spool| r.is_specialization_of(t, spool))
        })
    }

    /// `None` clears the set (Java `null`).
    pub fn set_spool_types(&mut self, spool_types: Option<HashSet<MediaType>>) {
        self.spool_types = spool_types.unwrap_or_default();
    }

    pub fn spool_types(&self) -> &HashSet<MediaType> {
        &self.spool_types
    }

    pub fn set_media_type_registry(&mut self, registry: Option<Arc<MediaTypeRegistry>>) {
        self.media_type_registry = registry;
    }

    pub fn media_type_registry(&self) -> Option<&Arc<MediaTypeRegistry>> {
        self.media_type_registry.as_ref()
    }
}
