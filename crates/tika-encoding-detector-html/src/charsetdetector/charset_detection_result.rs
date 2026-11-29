// SPDX-License-Identifier: Apache-2.0

//! Port of `charsetdetector.CharsetDetectionResult`.

use tika_core::java::nio::charset::Charset;

use super::charset_aliases::get_charset_by_label;
use crate::tika_html_charset_aliases::java_trim;

/// Whether a charset was declared, and which. Found with no charset is a
/// declaration of an unknown one.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct CharsetDetectionResult {
    found: bool,
    charset: Option<Charset>,
}

impl CharsetDetectionResult {
    pub(crate) fn not_found() -> Self {
        Self::default()
    }

    pub(crate) fn is_found(&self) -> bool {
        self.found
    }

    /// `find(charsetName)`: `x-user-defined` is windows-1252, and a UTF-16
    /// charset is UTF-8 (the spec's rules).
    pub(crate) fn find(&mut self, charset_name: &str) {
        self.found = true;
        let mut name = java_trim(charset_name);
        if name == "x-user-defined" {
            name = "windows-1252";
        }
        self.charset = get_charset_by_label(name);
        if self
            .charset
            .is_some_and(|c| matches!(c.name(), "UTF-16LE" | "UTF-16BE") && c.is_jdk())
        {
            self.charset = Charset::for_name("UTF-8").ok();
        }
    }

    /// `None` even when found, for an invalid declared charset.
    pub(crate) fn get_charset(&self) -> Option<Charset> {
        self.charset
    }

    pub(crate) fn set_charset(&mut self, charset: Option<Charset>) {
        self.found = true;
        self.charset = charset;
    }
}
