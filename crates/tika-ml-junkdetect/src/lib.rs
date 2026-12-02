// SPDX-License-Identifier: Apache-2.0

//! Port of Apache Tika's `tika-ml-junkdetect`: the hashed n-gram
//! text-quality model ([`JunkDetector`], a [`TextQualityDetector`]) and the
//! junk-filter charset arbiter ([`JunkFilterEncodingDetector`], a meta
//! encoding detector).
//!
//! [`TextQualityDetector`]: tika_core::quality::TextQualityDetector

pub mod hashed_arbitration;
pub mod hashed_junk_model;
pub mod html_content_cleaner;
mod junk_detector;
mod junk_filter_encoding_detector;

use std::sync::Arc;

use tika_core::detect::EncodingDetector;
use tika_core::quality::TextQualityDetector;

pub use hashed_arbitration::Decision;
pub use hashed_junk_model::HashedJunkModel;
pub use junk_detector::{
    DEFAULT_MODEL, DEFAULT_MODEL_PROVENANCE, DEFAULT_MODEL_RESOURCE, JunkDetector, MIN_COVERAGE,
};
pub use junk_filter_encoding_detector::{
    Candidates, JunkFilterEncodingDetector, Rule, expand_html_entities, windows_sibling,
};

/// The encoding detectors this module's service file lists.
pub fn encoding_detectors() -> Vec<Arc<dyn EncodingDetector>> {
    vec![Arc::new(JunkFilterEncodingDetector::new())]
}

/// The text-quality detectors this module's service file lists.
pub fn text_quality_detectors() -> Vec<Arc<dyn TextQualityDetector>> {
    vec![Arc::new(JunkDetector::provider())]
}
