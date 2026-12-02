// SPDX-License-Identifier: Apache-2.0

//! Ports of `org.apache.tika.parser.csv.CSVResult` and `CSVParams`.

use tika_core::java::nio::charset::Charset;
use tika_core::mime::{MediaType, TEXT_PLAIN};

/// `CSVResult`: one delimiter hypothesis and its confidence. Ordered by
/// confidence, highest first (`compareTo`).
#[derive(Debug, Clone, PartialEq)]
pub struct CSVResult {
    confidence: f64,
    media_type: MediaType,
    delimiter: Option<char>,
}

impl CSVResult {
    /// `CSVResult.TEXT`: not delimited.
    pub fn text() -> Self {
        CSVResult::new(1.0, TEXT_PLAIN.clone(), None)
    }

    pub fn new(confidence: f64, media_type: MediaType, delimiter: Option<char>) -> Self {
        CSVResult {
            confidence,
            media_type,
            delimiter,
        }
    }

    pub fn get_media_type(&self) -> &MediaType {
        &self.media_type
    }

    pub fn get_delimiter(&self) -> Option<char> {
        self.delimiter
    }

    pub fn get_confidence(&self) -> f64 {
        self.confidence
    }

    /// `compareTo`: `Double.compare(o.confidence, this.confidence)`.
    pub fn compare_to(&self, o: &CSVResult) -> std::cmp::Ordering {
        o.confidence.total_cmp(&self.confidence)
    }
}

impl std::fmt::Display for CSVResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let d = self.delimiter.map_or("null".to_string(), String::from);
        write!(
            f,
            "CSVResult{{confidence={:?}, mediaType={}, delimiter={d}}}",
            self.confidence, self.media_type
        )
    }
}

/// `CSVParams`: what is known so far about a document: its type,
/// delimiter and charset.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CSVParams {
    pub media_type: Option<MediaType>,
    pub delimiter: Option<char>,
    pub charset: Option<Charset>,
}

impl CSVParams {
    pub fn is_empty(&self) -> bool {
        self.media_type.is_none() && self.delimiter.is_none() && self.charset.is_none()
    }

    pub fn is_complete(&self) -> bool {
        self.media_type.is_some() && self.delimiter.is_some() && self.charset.is_some()
    }
}
