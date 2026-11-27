// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.OverrideDetector`.

use std::io;

use crate::detect::Detector;
use crate::io::TikaInputStream;
use crate::metadata::{Metadata, tika_core_properties};
use crate::mime::{MediaType, OCTET_STREAM};
use crate::parser::ParseContext;

/// The type a parser or the user forced through
/// `CONTENT_TYPE_PARSER_OVERRIDE` (first) or `CONTENT_TYPE_USER_OVERRIDE`.
/// `DefaultDetector` runs it before every other loaded detector.
#[derive(Debug, Default, Clone, Copy)]
pub struct OverrideDetector;

impl OverrideDetector {
    pub fn new() -> Self {
        OverrideDetector
    }
}

impl Detector for OverrideDetector {
    fn detect(
        &self,
        _tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        _context: &ParseContext,
    ) -> io::Result<MediaType> {
        let value = metadata
            .get(&*tika_core_properties::CONTENT_TYPE_PARSER_OVERRIDE)
            .or_else(|| metadata.get(&*tika_core_properties::CONTENT_TYPE_USER_OVERRIDE));
        // Java returns MediaType.parse's null for an unparsable value
        Ok(value
            .and_then(MediaType::parse)
            .unwrap_or_else(|| OCTET_STREAM.clone()))
    }
}
