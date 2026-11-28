// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.enricher.CompositeContentEnricher`.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

use crate::mime::MediaType;
use crate::parser::enricher::content_enrichers::{self, unwrap};
use crate::parser::{ParseContext, Parser};

/// `CompositeContentEnricher`: the content enrichers by media type; the
/// top-level `"text-recognizers"` list, or what
/// [`content_enrichers::resolve`] found in the loaded parsers. Members are
/// keyed by their real types; a legacy `image/ocr-*` advertisement is
/// keyed under the real type, with a warning.
///
/// Java's identity sets compare members by `Arc` address.
#[derive(Clone, Default)]
pub struct CompositeContentEnricher {
    enricher_map: HashMap<MediaType, Vec<Arc<dyn Parser>>>,
    /// members that only advertise retired pseudo-types: text recognizers
    legacy_members: Vec<Arc<dyn Parser>>,
}

impl fmt::Debug for CompositeContentEnricher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CompositeContentEnricher")
            .field("types", &self.get_supported_types())
            .finish()
    }
}

fn contains(parsers: &[Arc<dyn Parser>], p: &Arc<dyn Parser>) -> bool {
    parsers.iter().any(|q| Arc::ptr_eq(q, p))
}

impl CompositeContentEnricher {
    /// `new CompositeContentEnricher(enrichers)`: each enricher under the
    /// types it supports (asked with an empty context), in list order.
    pub fn new(enrichers: Vec<Arc<dyn Parser>>) -> Self {
        let mut map: HashMap<MediaType, Vec<Arc<dyn Parser>>> = HashMap::new();
        let mut legacy = Vec::new();
        let empty = ParseContext::new();
        for enricher in &enrichers {
            let excluded = excluded_real_types(&**enricher);
            for media_type in enricher.get_supported_types(&empty) {
                if content_enrichers::is_legacy_ocr_type(&media_type) {
                    let engine = unwrap(enricher);
                    content_enrichers::warn_legacy_advertisement(&*engine);
                    if !engine.is_content_enricher() && !contains(&legacy, enricher) {
                        legacy.push(Arc::clone(enricher));
                    }
                }
                let key_type = content_enrichers::strip_legacy_ocr_prefix(&media_type.base_type());
                if excluded.contains(&key_type) {
                    continue;
                }
                let for_type = map.entry(key_type).or_default();
                if !contains(for_type, enricher) {
                    for_type.push(Arc::clone(enricher));
                }
            }
        }
        CompositeContentEnricher {
            enricher_map: map,
            legacy_members: legacy,
        }
    }

    /// `resolved(winners, legacyMembers)`: one engine per type.
    pub(crate) fn resolved(
        winners: HashMap<MediaType, Arc<dyn Parser>>,
        legacy_members: Vec<Arc<dyn Parser>>,
    ) -> Self {
        CompositeContentEnricher {
            enricher_map: winners.into_iter().map(|(k, v)| (k, vec![v])).collect(),
            legacy_members,
        }
    }

    /// `getEnrichers(mediaType)`: in config order, empty when none;
    /// parameters are ignored.
    pub fn get_enrichers(&self, media_type: &MediaType) -> &[Arc<dyn Parser>] {
        self.enricher_map
            .get(&media_type.base_type())
            .map_or(&[], Vec::as_slice)
    }

    /// `getSupportedTypes()` (sorted; Java's is a hash set).
    pub fn get_supported_types(&self) -> BTreeSet<MediaType> {
        self.enricher_map.keys().cloned().collect()
    }

    /// `isEmpty()`: no type has an enricher, so enrichment is off.
    pub fn is_empty(&self) -> bool {
        self.enricher_map.is_empty()
    }

    /// `isLegacyClaimant(member)`: a member of
    /// [`get_enrichers`](Self::get_enrichers) that advertises only
    /// `image/ocr-*`; it counts as a text recognizer.
    pub fn is_legacy_claimant(&self, member: &Arc<dyn Parser>) -> bool {
        contains(&self.legacy_members, member)
    }
}

/// A decorator's excludes are literal; `image/tiff` must also drop a
/// legacy `image/ocr-tiff`.
fn excluded_real_types(enricher: &dyn Parser) -> HashSet<MediaType> {
    enricher
        .as_mime_filtering_decorator()
        .map(|d| {
            d.get_exclude_types()
                .iter()
                .map(MediaType::base_type)
                .collect()
        })
        .unwrap_or_default()
}
