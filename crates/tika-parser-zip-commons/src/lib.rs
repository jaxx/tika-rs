// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-parser-zip-commons`: zip container detection
//! (`org.apache.tika.detect.zip`) and the zip helpers the package parsers
//! share (`org.apache.tika.zip.utils`), over the commons-compress port in
//! `tika-commons-compress`.

use std::sync::Arc;

use tika_core::detect::Detector;

pub mod detect;
pub mod zip_utils;

pub use detect::{
    DefaultZipContainerDetector, StreamingDetectContext, StreamingZipContainerDetector,
    ZipContainerDetector, zip_container_detectors,
};

/// The detectors this module registers (`@TikaComponent`):
/// [`DefaultZipContainerDetector`].
pub fn detectors() -> Vec<Arc<dyn Detector>> {
    vec![Arc::new(DefaultZipContainerDetector::new())]
}
