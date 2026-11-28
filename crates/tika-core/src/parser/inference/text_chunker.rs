// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.inference.TextChunker`.

use std::ops::Range;

/// `TextChunker`: cuts a document's text into the pieces a `TEXT` binding
/// sends to its engine. Configured per binding under `"chunker"`.
pub trait TextChunker: Send + Sync {
    /// `spans(text)`: the chunks' half-open ranges, in document order, in
    /// UTF-16 units as Java's `int[] {start, end}`.
    fn spans(&self, text: &str) -> Vec<Range<usize>>;
}
