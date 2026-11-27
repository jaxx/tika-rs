// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect` (as needed so far).

mod magic_detector;
pub mod text_binary_classifier;
mod text_detector;
mod text_statistics;
mod xml_root_extractor;

use std::fmt;
use std::io;

pub use magic_detector::MagicDetector;
pub use text_detector::TextDetector;
pub use text_statistics::TextStatistics;
pub use xml_root_extractor::{QName, XmlRootExtractor};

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
}
