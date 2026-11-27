// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.DefaultDetector`.

use std::cmp::Ordering;
use std::io;
use std::ops::Deref;
use std::sync::Arc;

use crate::detect::composite_detector::{composite_detect, detect_overrides};
use crate::detect::{Detector, OverrideDetector};
use crate::io::TikaInputStream;
use crate::java::java_compare;
use crate::metadata::{Metadata, tika_core_properties};
use crate::mime::{MediaType, MimeTypes, OCTET_STREAM};
use crate::parser::ParseContext;

/// The shared default types, or a caller's own.
#[derive(Debug, Clone)]
enum Types {
    Default(&'static MimeTypes),
    Own(Arc<MimeTypes>),
}

impl Deref for Types {
    type Target = MimeTypes;
    fn deref(&self) -> &MimeTypes {
        match self {
            Types::Default(t) => t,
            Types::Own(t) => t,
        }
    }
}

/// Magic detection by `MimeTypes`, then the loaded detectors (container
/// detectors and the like); the more specific answer wins.
///
/// Java discovers the other detectors with its `ServiceLoader`; here the
/// caller passes them (see [`with_detectors`](Self::with_detectors)).
/// tika-core itself provides none.
#[derive(Debug, Clone)]
pub struct DefaultDetector {
    types: Types,
    detectors: Vec<Arc<dyn Detector>>,
    excluded: Vec<String>,
}

impl Default for DefaultDetector {
    fn default() -> Self {
        Self::new()
    }
}

/// `CompareUtils.compareClassName`: by name, but a Tika class (here a
/// type in a `tika_*` crate) after any other.
pub(crate) fn compare_class_name(a: &str, b: &str) -> Ordering {
    let tika_a = a.starts_with("tika_");
    let tika_b = b.starts_with("tika_");
    if tika_a == tika_b {
        java_compare(a, b)
    } else if tika_a {
        Ordering::Greater
    } else {
        Ordering::Less
    }
}

impl DefaultDetector {
    /// `new DefaultDetector()`: the default types and no other detectors.
    pub fn new() -> Self {
        Self::build(
            Types::Default(MimeTypes::get_default_mime_types()),
            Vec::new(),
            &[],
        )
    }

    /// `new DefaultDetector(MimeTypes)`.
    pub fn with_mime_types(types: Arc<MimeTypes>) -> Self {
        Self::build(Types::Own(types), Vec::new(), &[])
    }

    /// `new DefaultDetector(types, loader, excludeDetectors)`: `detectors`
    /// are what Java's `ServiceLoader` would find. Those whose
    /// [`class_name`](Detector::class_name) is in `exclude` are dropped;
    /// the rest are ordered by class name (Tika's own last) with an
    /// [`OverrideDetector`] moved to the front. `types` defaults to the
    /// shared default types.
    pub fn with_detectors(
        types: Option<Arc<MimeTypes>>,
        detectors: Vec<Arc<dyn Detector>>,
        exclude: &[&str],
    ) -> Self {
        let types = match types {
            Some(t) => Types::Own(t),
            None => Types::Default(MimeTypes::get_default_mime_types()),
        };
        Self::build(types, detectors, exclude)
    }

    fn build(types: Types, detectors: Vec<Arc<dyn Detector>>, exclude: &[&str]) -> Self {
        let mut detectors: Vec<Arc<dyn Detector>> = detectors
            .into_iter()
            .filter(|d| !exclude.contains(&d.class_name()))
            .collect();
        detectors.sort_by(|a, b| compare_class_name(a.class_name(), b.class_name()));
        //look for the override index and put that first
        let override_name = std::any::type_name::<OverrideDetector>();
        if let Some(i) = detectors
            .iter()
            .position(|d| d.class_name() == override_name)
        {
            let d = detectors.remove(i);
            detectors.insert(0, d);
        }
        DefaultDetector {
            types,
            detectors,
            excluded: exclude.iter().map(|s| s.to_string()).collect(),
        }
    }

    /// The loaded detectors, in the order they run.
    pub fn get_detectors(&self) -> &[Arc<dyn Detector>] {
        &self.detectors
    }

    /// The class names excluded when this detector was built.
    pub fn get_excluded_classes(&self) -> &[String] {
        &self.excluded
    }

    fn most_specific(&self, magic: MediaType, detected: MediaType) -> MediaType {
        let registry = self.types.get_media_type_registry();
        // Start with magic type as baseline if valid
        let mut best = magic;
        // Container detectors may find more specific types (e.g., OLE ->
        // msword) or less specific (e.g., commons-compress tar vs magic
        // gtar); the registry decides which is more specific
        if detected != *OCTET_STREAM {
            if best == *OCTET_STREAM || registry.is_specialization_of(&detected, &best) {
                best = detected;
            } else if !registry.is_specialization_of(&best, &detected) {
                // Neither is a specialization of the other - prefer
                // container detection for unrelated types
                best = detected;
            }
            // else: best is already more specific than detected
        }
        best
    }
}

impl Detector for DefaultDetector {
    fn detect(
        &self,
        mut tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        context: &ParseContext,
    ) -> io::Result<MediaType> {
        // An override short-circuits detection entirely, as in CompositeDetector.
        if let Some(t) = detect_overrides(metadata) {
            return Ok(t);
        }
        // 1. Magic detection via MimeTypes
        let magic = self.types.detect(tis.as_deref_mut(), metadata, context)?;
        metadata.set(
            &tika_core_properties::CONTENT_TYPE_MAGIC_DETECTED,
            magic.to_string().as_str(),
        );
        // 2. Run other detectors (container detectors, etc.); the registry
        // is looked up per comparison, so a detector may add types
        let detected = composite_detect(
            &self.detectors,
            |a, b| {
                self.types
                    .get_media_type_registry()
                    .is_specialization_of(a, b)
            },
            tis,
            metadata,
            context,
        )?;
        // 3. Return most specific. No text re-sniff: MimeTypes judged text
        // over its full prefix, and a shorter window calls a text header on
        // a binary body text.
        Ok(self.most_specific(magic, detected))
    }
}
