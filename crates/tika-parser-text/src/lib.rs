// SPDX-License-Identifier: Apache-2.0

//! Port of Java Tika's `tika-parser-text-module`: plain text and
//! delimited text (CSV, TSV).

pub mod csv;
pub mod txt;

use std::sync::Arc;

use tika_core::parser::Parser;

pub use csv::TextAndCSVParser;
pub use txt::TXTParser;

/// The parsers this module registers with Java's `ServiceLoader`
/// (`@TikaComponent` with SPI): [`TextAndCSVParser`]. `TXTParser` is not
/// one (`spi = false`). `MarkdownParser` and `SubtitleParser` are not
/// ported yet.
pub fn parsers() -> Vec<Arc<dyn Parser>> {
    vec![Arc::new(TextAndCSVParser::new())]
}
