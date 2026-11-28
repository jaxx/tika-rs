// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.inference.InputKind`.

use std::fmt;

use crate::mime::MediaType;

/// `InputKind`: what a document releases to inference bindings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InputKind {
    Text,
    Pages,
    Images,
    Media,
}

/// Text that names other files (ffmpeg would open them).
const PLAYLISTS: [&str; 8] = [
    "audio/x-mpegurl",
    "application/vnd.apple.mpegurl",
    "video/vnd.mpegurl",
    "audio/x-scpls",
    "application/xspf+xml",
    "audio/x-ms-wax",
    "video/x-ms-wvx",
    "application/x-ms-asx",
];

impl InputKind {
    /// `of(type)`: `Images` for `image/*`, `Media` for `audio/*` and
    /// `video/*` (playlists excepted), else `None`.
    pub fn of(type_: Option<&MediaType>) -> Option<InputKind> {
        let type_ = type_?;
        if PLAYLISTS.contains(&type_.base_type().to_string().as_str()) {
            return None;
        }
        match type_.type_() {
            "image" => Some(InputKind::Images),
            "audio" | "video" => Some(InputKind::Media),
            _ => None,
        }
    }

    /// The Java constant's name.
    pub fn name(self) -> &'static str {
        match self {
            InputKind::Text => "TEXT",
            InputKind::Pages => "PAGES",
            InputKind::Images => "IMAGES",
            InputKind::Media => "MEDIA",
        }
    }
}

impl fmt::Display for InputKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
