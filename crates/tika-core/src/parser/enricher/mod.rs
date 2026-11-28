// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.enricher`: content enrichers (OCR,
//! captioning, ...) that a container parser invokes on bytes it has
//! parsed, and the checks that gate them.

mod composite_content_enricher;
mod content_enricher;
pub mod content_enrichers;
mod gated_enricher;
mod image_check;
mod image_probe;
pub mod ocr_warnings;

pub use composite_content_enricher::CompositeContentEnricher;
pub use content_enricher::{
    ContentEnricher, EnrichingParser, TextRecognizer, TextRecognizerSelection,
};
pub use content_enrichers::Suspension;
pub use gated_enricher::{GatedEnricher, SizeGatedEnricher};
pub use image_check::{ImageCheck, RecordedSizeCheck, Verdict};
pub use image_probe::ImageProbe;
