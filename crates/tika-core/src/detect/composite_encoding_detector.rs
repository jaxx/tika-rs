// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.CompositeEncodingDetector` and
//! `DefaultEncodingDetector`.

use std::io;
use std::sync::{Arc, Mutex};

use crate::detect::encoding_detector::{EncodingDetector, EncodingResult, ResultType, simple_name};
use crate::detect::encoding_detector_context::{
    EncodingDetectorContext, SharedEncodingDetectorContext,
};
use crate::detect::{BomDetector, MetadataCharsetDetector};
use crate::io::TikaInputStream;
use crate::java::java_format_fixed;
use crate::metadata::{Metadata, tika_core_properties};
use crate::parser::ParseContext;

/// `CompositeEncodingDetector`: the first detector with an answer wins,
/// unless one of them is a meta detector: then every other detector
/// runs, their results go into an [`EncodingDetectorContext`] and the
/// meta detector picks. Only one meta detector is used.
#[derive(Debug, Clone)]
pub struct CompositeEncodingDetector {
    detectors: Vec<Arc<dyn EncodingDetector>>,
    base_detectors: Vec<Arc<dyn EncodingDetector>>,
    meta_detector: Option<Arc<dyn EncodingDetector>>,
}

/// The base detectors and the meta detector.
type Partition = (
    Vec<Arc<dyn EncodingDetector>>,
    Option<Arc<dyn EncodingDetector>>,
);

fn partition(all: &[Arc<dyn EncodingDetector>]) -> Partition {
    let mut base = Vec::new();
    let mut meta: Option<Arc<dyn EncodingDetector>> = None;
    for d in all {
        if d.is_meta() {
            if meta.is_none() {
                meta = Some(Arc::clone(d));
            } else {
                log::warn!(
                    "Multiple MetaEncodingDetectors found; ignoring {}",
                    d.class_name()
                );
            }
        } else {
            base.push(Arc::clone(d));
        }
    }
    (base, meta)
}

impl CompositeEncodingDetector {
    /// `new CompositeEncodingDetector(detectors)`.
    pub fn new(detectors: Vec<Arc<dyn EncodingDetector>>) -> Self {
        Self::with_exclusions(detectors, &[])
    }

    /// `new CompositeEncodingDetector(detectors, excludeEncodingDetectors)`:
    /// detectors whose [`class_name`](EncodingDetector::class_name) is
    /// excluded are left out (Java also excludes subclasses).
    pub fn with_exclusions(detectors: Vec<Arc<dyn EncodingDetector>>, exclude: &[&str]) -> Self {
        let detectors: Vec<_> = detectors
            .into_iter()
            .filter(|d| !exclude.contains(&d.class_name()))
            .collect();
        let (base_detectors, meta_detector) = partition(&detectors);
        CompositeEncodingDetector {
            detectors,
            base_detectors,
            meta_detector,
        }
    }

    /// `getDetectors()`.
    pub fn get_detectors(&self) -> &[Arc<dyn EncodingDetector>] {
        &self.detectors
    }

    fn detect_first_match(
        &self,
        mut tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> io::Result<Vec<EncodingResult>> {
        for detector in &self.detectors {
            let name = simple_name(detector.class_name());
            log::trace!("chardet enter {name}");
            let results = detector.detect(tis.as_deref_mut(), metadata, context)?;
            if let Some(first) = results.first() {
                let detected = first.get_charset();
                log::trace!(
                    "chardet hit  {name} -> {} [{}] conf={}",
                    detected.name(),
                    first.get_result_type(),
                    first.get_confidence()
                );
                metadata.set(&tika_core_properties::DETECTED_ENCODING, detected.name());
                if name != "CompositeEncodingDetector" {
                    metadata.set(&tika_core_properties::ENCODING_DETECTOR, name);
                }
                return Ok(results);
            }
            log::trace!("chardet miss {name} (empty)");
        }
        log::trace!("chardet no detector returned a result");
        Ok(Vec::new())
    }

    fn detect_with_meta(
        &self,
        meta: &Arc<dyn EncodingDetector>,
        tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> io::Result<Vec<EncodingResult>> {
        let shared: Arc<SharedEncodingDetectorContext> =
            Arc::new(Mutex::new(EncodingDetectorContext::new()));
        context.set_arc(Some(Arc::clone(&shared)));
        let result = self.run_with_meta(meta, &shared, tis, metadata, context);
        // finally: the context never reaches recursive parsing
        context.set_arc::<SharedEncodingDetectorContext>(None);
        result
    }

    fn run_with_meta(
        &self,
        meta: &Arc<dyn EncodingDetector>,
        shared: &Arc<SharedEncodingDetectorContext>,
        mut tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> io::Result<Vec<EncodingResult>> {
        let lock = || shared.lock().unwrap_or_else(|e| e.into_inner());
        for detector in &self.base_detectors {
            let name = simple_name(detector.class_name());
            log::trace!("chardet enter {name}");
            let detected = detector.detect(tis.as_deref_mut(), metadata, context)?;
            if let Some(first) = detected.first() {
                log::trace!(
                    "chardet emit {name} -> {} [{}] conf={}",
                    first.get_charset().name(),
                    first.get_result_type(),
                    first.get_confidence()
                );
                lock().add_result(detected, name);
            } else {
                log::trace!("chardet miss {name} (empty)");
            }
        }
        let meta_name = simple_name(meta.class_name());
        log::trace!(
            "chardet meta enter {meta_name} (candidates={:?})",
            lock().get_unique_charsets()
        );
        let meta_results = meta.detect(tis, metadata, context)?;
        let ctx = lock().clone();
        let (final_results, detector_name) = if meta_results.is_empty() {
            log::trace!(
                "chardet meta {meta_name} abstained (arbitration={:?})",
                ctx.get_arbitration_info()
            );
            // the meta detector abstained: the first base detector's results
            match ctx.get_results().first() {
                Some(first) => (
                    first.get_encoding_results().to_vec(),
                    first.get_detector_name().to_string(),
                ),
                None => return Ok(Vec::new()),
            }
        } else {
            let winner = meta_results[0].get_charset();
            log::trace!(
                "chardet meta {meta_name} -> {} (arbitration={:?})",
                winner.name(),
                ctx.get_arbitration_info()
            );
            // credit the base detector that proposed the winner
            let name = ctx
                .get_results()
                .iter()
                .find(|r| r.get_charset() == winner)
                .map_or(meta_name, |r| r.get_detector_name())
                .to_string();
            (meta_results, name)
        };
        let detected = final_results[0].get_charset();
        metadata.set(&tika_core_properties::DETECTED_ENCODING, detected.name());
        metadata.set(
            &tika_core_properties::ENCODING_DETECTOR,
            detector_name.as_str(),
        );
        metadata.set(
            &tika_core_properties::ENCODING_DETECTION_TRACE,
            build_trace(&ctx).as_str(),
        );
        Ok(final_results)
    }
}

/// `buildTrace`: `Name->charset[TYPE](0.90), ... [arbitration]`.
fn build_trace(context: &EncodingDetectorContext) -> String {
    let mut sb = String::new();
    for r in context.get_results() {
        if !sb.is_empty() {
            sb.push_str(", ");
        }
        sb.push_str(r.get_detector_name());
        sb.push_str("->");
        sb.push_str(r.get_charset().name());
        sb.push('[');
        sb.push_str(&r.get_result_type().to_string());
        sb.push(']');
        if r.get_result_type() == ResultType::Statistical {
            sb.push('(');
            sb.push_str(&java_format_fixed(f64::from(r.get_confidence()), 2));
            sb.push(')');
        }
    }
    if let Some(info) = context.get_arbitration_info() {
        sb.push_str(" [");
        sb.push_str(info);
        sb.push(']');
    }
    sb
}

impl EncodingDetector for CompositeEncodingDetector {
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> io::Result<Vec<EncodingResult>> {
        match &self.meta_detector {
            Some(meta) => self.detect_with_meta(meta, tis, metadata, context),
            None => self.detect_first_match(tis, metadata, context),
        }
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.detect.CompositeEncodingDetector"
    }
}

/// `DefaultEncodingDetector`: a composite over the detectors Java's
/// `ServiceLoader` finds, in service-file order, each class once.
#[derive(Debug, Clone)]
pub struct DefaultEncodingDetector(CompositeEncodingDetector);

impl Default for DefaultEncodingDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl DefaultEncodingDetector {
    /// `new DefaultEncodingDetector()`: tika-core's service file lists the
    /// BOM and metadata-charset detectors.
    pub fn new() -> Self {
        Self::with_detectors(tika_core_encoding_detectors(), &[])
    }

    /// `new DefaultEncodingDetector(loader, exclude)`: `detectors` are what
    /// the `ServiceLoader` would find.
    pub fn with_detectors(detectors: Vec<Arc<dyn EncodingDetector>>, exclude: &[&str]) -> Self {
        // loadServiceProviders: each class once
        let mut seen = Vec::new();
        let detectors = detectors
            .into_iter()
            .filter(|d| {
                let fresh = !seen.contains(&d.class_name());
                seen.push(d.class_name());
                fresh
            })
            .collect();
        DefaultEncodingDetector(CompositeEncodingDetector::with_exclusions(
            detectors, exclude,
        ))
    }

    pub fn get_detectors(&self) -> &[Arc<dyn EncodingDetector>] {
        self.0.get_detectors()
    }
}

/// tika-core's `META-INF/services/org.apache.tika.detect.EncodingDetector`.
pub fn tika_core_encoding_detectors() -> Vec<Arc<dyn EncodingDetector>> {
    vec![Arc::new(BomDetector), Arc::new(MetadataCharsetDetector)]
}

impl EncodingDetector for DefaultEncodingDetector {
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> io::Result<Vec<EncodingResult>> {
        self.0.detect(tis, metadata, context)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.detect.DefaultEncodingDetector"
    }
}
