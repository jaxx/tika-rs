// SPDX-License-Identifier: Apache-2.0

//! Port of Tika's `tika-parser-pkg-module`, as far as it goes: the
//! compressed-stream parser ([`CompressorParser`]), the ar/cpio/tar parser
//! ([`PackageParser`]) and the gzip specialization detector, over the
//! Commons Compress port in `tika-commons-compress`. See the README for
//! what is not ported yet.

use std::sync::Arc;

use tika_core::detect::Detector;
use tika_core::parser::Parser;

pub mod abstract_archive_parser;
pub mod compressor_parser;
pub mod gzip_specialization_detector;
pub mod package_parser;

pub use compressor_parser::{CompressorParser, CompressorParserConfig, CompressorParserOptions};
pub use gzip_specialization_detector::GZipSpecializationDetector;
pub use package_parser::PackageParser;

/// The module's service-loaded parsers (`@TikaComponent`), as ported.
pub fn parsers() -> Vec<Arc<dyn Parser>> {
    vec![
        Arc::new(CompressorParser::default()),
        Arc::new(PackageParser),
    ]
}

/// The module's service-loaded detectors, as ported.
pub fn detectors() -> Vec<Arc<dyn Detector>> {
    vec![Arc::new(GZipSpecializationDetector)]
}
