// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.inference.MediaConfig`.

use crate::error::TikaError;

/// `MediaConfig.Segment`: one window of the grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    seconds: i32,
    overlap: i32,
}

impl Default for Segment {
    fn default() -> Self {
        Segment {
            seconds: 25,
            overlap: 5,
        }
    }
}

impl Segment {
    pub fn get_seconds(&self) -> i32 {
        self.seconds
    }

    pub fn set_seconds(&mut self, seconds: i32) {
        self.seconds = seconds;
    }

    /// `getOverlap()`: seconds each segment extends past the next one's
    /// start; the longest event kept whole.
    pub fn get_overlap(&self) -> i32 {
        self.overlap
    }

    pub fn set_overlap(&mut self, overlap: i32) {
        self.overlap = overlap;
    }
}

/// `MediaConfig`: the `"media"` parse-context block, how audio and video
/// are cut into segments before a `MEDIA` binding sees them. One grid per
/// document, shared by every binding. Defaults: 25 s windows, 5 s
/// overlap, 480 segments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaConfig {
    segment: Segment,
    max_segments: i32,
}

impl Default for MediaConfig {
    fn default() -> Self {
        MediaConfig {
            segment: Segment::default(),
            max_segments: 480,
        }
    }
}

impl MediaConfig {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_segment(&self) -> &Segment {
        &self.segment
    }

    /// Java mutates the segment `getSegment()` returns.
    pub fn get_segment_mut(&mut self) -> &mut Segment {
        &mut self.segment
    }

    /// `setSegment(segment)`: `None` is the default segment.
    pub fn set_segment(&mut self, segment: Option<Segment>) {
        self.segment = segment.unwrap_or_default();
    }

    /// `getMaxSegments()`: segments per document; -1 for no limit.
    pub fn get_max_segments(&self) -> i32 {
        self.max_segments
    }

    pub fn set_max_segments(&mut self, max_segments: i32) {
        self.max_segments = max_segments;
    }

    /// `Initializable.initialize()`.
    pub fn initialize(&self) -> Result<(), TikaError> {
        let s = &self.segment;
        if s.seconds <= 0 || s.overlap < 0 || s.overlap >= s.seconds {
            return Err(TikaError::config(format!(
                "media.segment needs seconds > overlap >= 0, not {}/{}",
                s.seconds, s.overlap
            )));
        }
        if self.max_segments == 0 || self.max_segments < -1 {
            return Err(TikaError::config(format!(
                "media.maxSegments must be -1 (no limit) or positive, not {}",
                self.max_segments
            )));
        }
        Ok(())
    }
}
