// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.OverrideEncodingDetector`.

use std::io;

use crate::detect::encoding_detector::{EncodingDetector, EncodingResult, ResultType};
use crate::io::TikaInputStream;
use crate::java::nio::charset::{Charset, CharsetError};
use crate::metadata::Metadata;
use crate::parser::ParseContext;

/// `OverrideEncodingDetector`: always the configured charset, as a
/// declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverrideEncodingDetector {
    charset: Charset,
}

/// `OverrideEncodingDetector.Config`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverrideEncodingDetectorConfig {
    pub charset: String,
}

impl Default for OverrideEncodingDetectorConfig {
    fn default() -> Self {
        OverrideEncodingDetectorConfig {
            charset: "UTF-8".to_string(),
        }
    }
}

impl Default for OverrideEncodingDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl OverrideEncodingDetector {
    /// `DEFAULT_CHARSET`'s name.
    pub const DEFAULT_CHARSET: &'static str = "UTF-8";

    /// `new OverrideEncodingDetector()`: UTF-8.
    pub fn new() -> Self {
        Self::with_charset(Charset::for_name(Self::DEFAULT_CHARSET).expect("UTF-8"))
    }

    /// `new OverrideEncodingDetector(Charset)`.
    pub fn with_charset(charset: Charset) -> Self {
        OverrideEncodingDetector { charset }
    }

    /// `new OverrideEncodingDetector(Config)`: `Charset.forName` fails as
    /// Java's does.
    pub fn with_config(config: &OverrideEncodingDetectorConfig) -> Result<Self, CharsetError> {
        Ok(Self::with_charset(Charset::for_name(&config.charset)?))
    }

    pub fn get_charset(&self) -> Charset {
        self.charset
    }
}

impl EncodingDetector for OverrideEncodingDetector {
    fn detect(
        &self,
        _tis: Option<&mut TikaInputStream>,
        _metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> io::Result<Vec<EncodingResult>> {
        Ok(vec![EncodingResult::with_type(
            self.charset,
            1.0,
            Some(self.charset.name()),
            ResultType::Declarative,
        )])
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.detect.OverrideEncodingDetector"
    }
}
