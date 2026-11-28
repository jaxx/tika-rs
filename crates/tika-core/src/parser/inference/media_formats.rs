// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.inference.MediaFormats`.

use crate::error::TikaError;
use crate::parser::ParseContext;

/// `DEFAULT_ALLOWED_FORMATS`.
pub const DEFAULT_ALLOWED_FORMATS: [&str; 28] = [
    "mov",
    "matroska",
    "avi",
    "asf",
    "flv",
    "mpegts",
    "mpeg",
    "mp3",
    "wav",
    "w64",
    "aiff",
    "flac",
    "ogg",
    "aac",
    "ac3",
    "eac3",
    "amr",
    "caf",
    "au",
    "wv",
    "ape",
    "mxf",
    "rm",
    "dv",
    "m4v",
    "mpegvideo",
    "h264",
    "hevc",
];

/// `MediaFormats`: the `"media-formats"` parse-context block, the ffmpeg
/// demuxers audio and video may be read with before a `MEDIA` binding
/// sees them. Loaded from the config's `parse-context` and not settable
/// per request (Java `@OperatorOnly`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaFormats {
    allowed_formats: Vec<String>,
}

impl Default for MediaFormats {
    fn default() -> Self {
        MediaFormats {
            allowed_formats: DEFAULT_ALLOWED_FORMATS
                .iter()
                .map(|s| s.to_string())
                .collect(),
        }
    }
}

/// `[A-Za-z0-9_]+`, the whole name.
fn is_format_name(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

impl MediaFormats {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_allowed_formats(&self) -> &[String] {
        &self.allowed_formats
    }

    /// `setAllowedFormats(formats)`: replaces the defaults, does not add
    /// to them; `None` is the defaults.
    pub fn set_allowed_formats(&mut self, allowed_formats: Option<Vec<String>>) {
        self.allowed_formats = allowed_formats.unwrap_or_else(|| Self::default().allowed_formats);
    }

    /// `Initializable.initialize()`.
    pub fn initialize(&self) -> Result<(), TikaError> {
        if self.allowed_formats.is_empty() {
            return Err(TikaError::config(
                "media-formats.allowedFormats must name at least one format",
            ));
        }
        if let Some(bad) = self.allowed_formats.iter().find(|f| !is_format_name(f)) {
            return Err(TikaError::config(format!(
                "media-formats.allowedFormats: not a format name: {bad}"
            )));
        }
        Ok(())
    }

    /// `get(context)`: the context's formats, or the defaults.
    pub fn get(context: Option<&ParseContext>) -> MediaFormats {
        context
            .and_then(|c| c.get::<MediaFormats>())
            .cloned()
            .unwrap_or_default()
    }
}
