// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.DefaultProbDetector`.

use std::io;
use std::sync::Arc;

use crate::detect::{CompositeDetector, Detector};
use crate::io::TikaInputStream;
use crate::metadata::Metadata;
use crate::mime::{MediaType, MimeTypes, ProbabilisticMimeDetectionSelector};
use crate::parser::ParseContext;
use crate::utils::compare_utils::compare_class_name;

/// [`DefaultDetector`](crate::detect::DefaultDetector) with a
/// [`ProbabilisticMimeDetectionSelector`] in place of plain `MimeTypes`:
/// a [`CompositeDetector`] over the loaded detectors, then the selector.
///
/// Java discovers the other detectors with its `ServiceLoader`; here the
/// caller passes them. tika-core itself provides none.
#[derive(Debug, Clone)]
pub struct DefaultProbDetector {
    composite: CompositeDetector,
}

impl Default for DefaultProbDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl DefaultProbDetector {
    /// `new DefaultProbDetector()`: the default types.
    pub fn new() -> Self {
        Self::with_selector(ProbabilisticMimeDetectionSelector::new(), Vec::new())
    }

    /// `new DefaultProbDetector(MimeTypes)`.
    pub fn with_mime_types(types: Arc<MimeTypes>) -> Self {
        Self::with_selector(
            ProbabilisticMimeDetectionSelector::with_mime_types(types),
            Vec::new(),
        )
    }

    /// `new DefaultProbDetector(selector, loader)`: `detectors` are what
    /// Java's `ServiceLoader` would find, ordered by class name (Tika's
    /// own last), with the selector after them.
    pub fn with_selector(
        selector: ProbabilisticMimeDetectionSelector,
        mut detectors: Vec<Arc<dyn Detector>>,
    ) -> Self {
        detectors.sort_by(|a, b| compare_class_name(a.class_name(), b.class_name()));
        let registry = (*selector.get_media_type_registry()).clone();
        detectors.push(Arc::new(selector));
        DefaultProbDetector {
            composite: CompositeDetector::with_registry(registry, detectors, &[]),
        }
    }

    /// `getDetectors()`.
    pub fn get_detectors(&self) -> &[Arc<dyn Detector>] {
        self.composite.get_detectors()
    }
}

impl Detector for DefaultProbDetector {
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        context: &ParseContext,
    ) -> io::Result<MediaType> {
        self.composite.detect(tis, metadata, context)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.detect.DefaultProbDetector"
    }
}
