// SPDX-License-Identifier: Apache-2.0

//! Port of Java Tika's `tika-parser-text-module`: plain text and
//! delimited text (CSV, TSV).

pub mod csv;
pub mod markdown;
pub mod subtitle;
pub mod txt;

use std::sync::Arc;

use tika_core::parser::Parser;

pub use csv::TextAndCSVParser;
pub use markdown::MarkdownParser;
pub use subtitle::SubtitleParser;
pub use txt::TXTParser;

/// The parsers this module registers with Java's `ServiceLoader`
/// (`@TikaComponent` with SPI): [`TextAndCSVParser`], [`MarkdownParser`] and
/// [`SubtitleParser`]. `TXTParser` is not one (`spi = false`).
pub fn parsers() -> Vec<Arc<dyn Parser>> {
    vec![
        Arc::new(TextAndCSVParser::new()),
        Arc::new(MarkdownParser::new()),
        Arc::new(SubtitleParser::new()),
    ]
}
