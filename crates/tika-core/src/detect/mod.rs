// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect` (as needed so far).

mod auto_detect_reader;
mod bom_detector;
pub mod charset_supersets;
mod composite_detector;
mod composite_encoding_detector;
mod default_detector;
mod default_prob_detector;
pub mod detect_helper;
mod encoding_detector;
mod encoding_detector_context;
mod file_command_detector;
pub mod high_byte_letter_stats;
mod magic_detector;
mod metadata_charset_detector;
mod name_detector;
mod no_op_detector;
mod override_detector;
mod override_encoding_detector;
pub mod text_binary_classifier;
mod text_detector;
mod text_statistics;
mod xml_root_extractor;
mod zero_size_file_detector;

use std::fmt;
use std::io;

pub use auto_detect_reader::AutoDetectReader;
pub use bom_detector::BomDetector;
pub use composite_detector::CompositeDetector;
pub use composite_encoding_detector::{
    CompositeEncodingDetector, DefaultEncodingDetector, tika_core_encoding_detectors,
};
pub use default_detector::DefaultDetector;
pub use default_prob_detector::DefaultProbDetector;
pub use encoding_detector::{
    EncodingDetector, EncodingResult, FnEncodingDetector, ResultType, simple_name,
};
pub use encoding_detector_context::{
    DetectorResult, EncodingDetectorContext, EncodingProbeCache, SharedEncodingDetectorContext,
};
pub use file_command_detector::{FILE_MIME, FileCommandDetector};
pub use magic_detector::MagicDetector;
pub use metadata_charset_detector::MetadataCharsetDetector;
pub use name_detector::NameDetector;
pub use no_op_detector::NoOpDetector;
pub use override_detector::OverrideDetector;
pub use override_encoding_detector::{OverrideEncodingDetector, OverrideEncodingDetectorConfig};
pub use text_detector::TextDetector;
pub use text_statistics::TextStatistics;
pub use xml_root_extractor::{QName, XmlRootExtractor};
pub use zero_size_file_detector::ZeroSizeFileDetector;

use crate::io::TikaInputStream;
use crate::metadata::Metadata;
use crate::mime::MediaType;
use crate::parser::ParseContext;

/// Port of `org.apache.tika.detect.Detector`: content type detection.
///
/// `tis` is `None` for Java's `null` stream (detect from metadata only). A
/// detector that reads must leave the stream where it found it (Java:
/// `mark`/`reset`). Detectors are shared across threads.
pub trait Detector: fmt::Debug + Send + Sync {
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        context: &ParseContext,
    ) -> io::Result<MediaType>;

    /// Java `getClass().getName()`, as a Rust type path: orders loaded
    /// detectors and excludes them by class.
    fn class_name(&self) -> &'static str {
        std::any::type_name::<Self>()
    }
}
