// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect` (as needed so far).

mod composite_detector;
mod default_detector;
mod default_prob_detector;
mod magic_detector;
mod name_detector;
mod no_op_detector;
mod override_detector;
pub mod text_binary_classifier;
mod text_detector;
mod text_statistics;
mod xml_root_extractor;
mod zero_size_file_detector;

use std::fmt;
use std::io;

pub use composite_detector::CompositeDetector;
pub use default_detector::DefaultDetector;
pub use default_prob_detector::DefaultProbDetector;
pub use magic_detector::MagicDetector;
pub use name_detector::NameDetector;
pub use no_op_detector::NoOpDetector;
pub use override_detector::OverrideDetector;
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
