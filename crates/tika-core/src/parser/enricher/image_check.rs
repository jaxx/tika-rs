// SPDX-License-Identifier: Apache-2.0

//! Ports of `org.apache.tika.parser.enricher.ImageCheck` and
//! `RecordedSizeCheck`.

use std::io;

use crate::metadata::{Metadata, tiff};
use crate::parser::ParseContext;
use crate::parser::enricher::ImageProbe;

/// `ImageCheck`: one test of an image before a text recognizer sees it. A
/// closure of the same shape is one.
pub trait ImageCheck: Send + Sync {
    /// `check(image, metadata, context)`.
    fn check(
        &self,
        image: &mut ImageProbe<'_>,
        metadata: &Metadata,
        context: &ParseContext,
    ) -> io::Result<Verdict>;
}

impl<F> ImageCheck for F
where
    F: Fn(&mut ImageProbe<'_>, &Metadata, &ParseContext) -> io::Result<Verdict> + Send + Sync,
{
    fn check(
        &self,
        image: &mut ImageProbe<'_>,
        metadata: &Metadata,
        context: &ParseContext,
    ) -> io::Result<Verdict> {
        self(image, metadata, context)
    }
}

/// `ImageCheck.Verdict`: admitted, or skipped for a reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    admitted: bool,
    reason: Option<String>,
}

impl Verdict {
    /// `admit()`.
    pub fn admit() -> Self {
        Verdict {
            admitted: true,
            reason: None,
        }
    }

    /// `skip(reason)`.
    pub fn skip(reason: impl Into<String>) -> Self {
        Verdict {
            admitted: false,
            reason: Some(reason.into()),
        }
    }

    pub fn admitted(&self) -> bool {
        self.admitted
    }

    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }
}

/// `RecordedSizeCheck`: refuses (`image-too-small`) an image whose
/// recorded width or height is under the minimum; an image of unknown size
/// passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordedSizeCheck {
    min_width: i32,
    min_height: i32,
}

impl RecordedSizeCheck {
    pub fn new(min_width: i32, min_height: i32) -> Self {
        RecordedSizeCheck {
            min_width,
            min_height,
        }
    }

    pub fn get_min_width(&self) -> i32 {
        self.min_width
    }

    pub fn get_min_height(&self) -> i32 {
        self.min_height
    }

    /// `tooSmall(metadata, minWidth, minHeight)`: a recorded
    /// `tiff:ImageWidth` or `tiff:ImageLength` under the minimum.
    pub fn too_small(metadata: &Metadata, min_width: i32, min_height: i32) -> bool {
        let width = metadata.get_int(&tiff::IMAGE_WIDTH);
        let height = metadata.get_int(&tiff::IMAGE_LENGTH);
        width.is_some_and(|w| w < min_width) || height.is_some_and(|h| h < min_height)
    }
}

impl ImageCheck for RecordedSizeCheck {
    fn check(
        &self,
        _image: &mut ImageProbe<'_>,
        metadata: &Metadata,
        _context: &ParseContext,
    ) -> io::Result<Verdict> {
        Ok(
            if Self::too_small(metadata, self.min_width, self.min_height) {
                Verdict::skip("image-too-small")
            } else {
                Verdict::admit()
            },
        )
    }
}
