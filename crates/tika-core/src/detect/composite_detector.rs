// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.CompositeDetector`.

use std::io;
use std::sync::Arc;

use crate::config::TempLimits;
use crate::detect::Detector;
use crate::error::TikaError;
use crate::io::TikaInputStream;
use crate::java::java_is_blank;
use crate::metadata::{Metadata, tika_core_properties};
use crate::mime::{MediaType, MediaTypeRegistry, OCTET_STREAM};
use crate::parser::ParseContext;

/// Runs every component detector and keeps the most specific answer
/// (a later one wins when it specializes the type found so far).
#[derive(Debug, Clone)]
pub struct CompositeDetector {
    registry: MediaTypeRegistry,
    detectors: Vec<Arc<dyn Detector>>,
}

impl CompositeDetector {
    /// `new CompositeDetector(registry, detectors, excludeDetectors)`:
    /// detectors whose [`class_name`](Detector::class_name) is in
    /// `exclude` are dropped.
    pub fn with_registry(
        registry: MediaTypeRegistry,
        detectors: Vec<Arc<dyn Detector>>,
        exclude: &[&str],
    ) -> Self {
        let detectors = detectors
            .into_iter()
            .filter(|d| !exclude.contains(&d.class_name()))
            .collect();
        CompositeDetector {
            registry,
            detectors,
        }
    }

    /// `new CompositeDetector(List<Detector>)`: an empty registry (only
    /// the built-in `text/plain` / `application/octet-stream` rules).
    pub fn new(detectors: Vec<Arc<dyn Detector>>) -> Self {
        Self::with_registry(MediaTypeRegistry::new(), detectors, &[])
    }

    /// The component detectors.
    pub fn get_detectors(&self) -> &[Arc<dyn Detector>] {
        &self.detectors
    }
}

/// `detectOverrides(metadata)`: a parseable user override, else a
/// parseable parser override.
pub(crate) fn detect_overrides(metadata: &Metadata) -> Option<MediaType> {
    [
        &*tika_core_properties::CONTENT_TYPE_USER_OVERRIDE,
        &*tika_core_properties::CONTENT_TYPE_PARSER_OVERRIDE,
    ]
    .into_iter()
    .filter_map(|p| metadata.get(p))
    .filter(|v| !java_is_blank(v))
    .find_map(MediaType::parse)
}

/// `CompositeDetector.detect` over `detectors`, with `is_specialization`
/// standing in for the registry.
pub(crate) fn composite_detect(
    detectors: &[Arc<dyn Detector>],
    is_specialization: impl Fn(&MediaType, &MediaType) -> bool,
    mut tis: Option<&mut TikaInputStream>,
    metadata: &mut Metadata,
    context: &ParseContext,
) -> io::Result<MediaType> {
    // parsers detect on streams they made before any extractor has seen them
    TempLimits::apply(tis.as_deref(), Some(context)).map_err(TikaError::into_io_error)?;
    if let Some(t) = detect_overrides(metadata) {
        return Ok(t);
    }
    let mut t = OCTET_STREAM.clone();
    //we have to iterate through all detectors because the override detector may
    //be within a CompositeDetector
    for detector in detectors {
        let detected = detector.detect(tis.as_deref_mut(), metadata, context)?;
        if is_specialization(&detected, &t) {
            t = detected;
        }
    }
    Ok(t)
}

impl Detector for CompositeDetector {
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        context: &ParseContext,
    ) -> io::Result<MediaType> {
        composite_detect(
            &self.detectors,
            |a, b| self.registry.is_specialization_of(a, b),
            tis,
            metadata,
            context,
        )
    }
}
