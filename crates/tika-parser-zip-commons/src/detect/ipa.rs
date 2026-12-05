// SPDX-License-Identifier: Apache-2.0

//! `IPADetector`: iOS application archives.

use std::io::{self, Read};
use std::sync::LazyLock;

use regex::Regex;
use tika_commons_compress::archivers::zip::{ZipArchiveEntry, ZipFile};
use tika_core::io::TikaInputStream;
use tika_core::mime::MediaType;

use super::{StreamingDetectContext, ZipContainerDetector, application};

/// Java's `.*`: no line terminators.
const JAVA_DOT_STAR: &str = r"[^\n\r\x{85}\x{2028}\x{2029}]*";

/// The entries an IPA must have, every one matched by some entry name.
static IPA_ENTRY_PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"^Payload/$",
        r"^Payload/.*\.app/$",
        r"^Payload/.*\.app/_CodeSignature/$",
        r"^Payload/.*\.app/_CodeSignature/CodeResources$",
        r"^Payload/.*\.app/Info\.plist$",
        r"^Payload/.*\.app/PkgInfo$",
    ]
    .iter()
    // Java's `.` matches no line terminator; `matches()` anchors the whole name
    .map(|p| Regex::new(&p.replace(".*", JAVA_DOT_STAR)).expect("valid pattern"))
    .collect()
});

/// `IPADetector`.
#[derive(Debug, Default)]
pub struct IPADetector;

/// `TmpPatterns`: the patterns no entry has matched yet.
struct TmpPatterns(Vec<usize>);

impl TmpPatterns {
    fn new() -> Self {
        TmpPatterns((0..IPA_ENTRY_PATTERNS.len()).collect())
    }

    /// `patterns.removeIf(p -> p.matcher(name).matches())`; true when none
    /// is left.
    fn update(&mut self, name: &str) -> bool {
        self.0.retain(|&i| !IPA_ENTRY_PATTERNS[i].is_match(name));
        self.0.is_empty()
    }
}

fn ipa() -> MediaType {
    application("x-itunes-ipa")
}

impl ZipContainerDetector for IPADetector {
    fn detect(&self, zip: &ZipFile, _tis: &mut TikaInputStream) -> io::Result<Option<MediaType>> {
        let mut tmp = TmpPatterns::new();
        for entry in zip.get_entries() {
            if tmp.update(entry.get_name()) {
                return Ok(Some(ipa()));
            }
        }
        Ok(None)
    }

    fn streaming_detect_update(
        &self,
        zae: &ZipArchiveEntry,
        _zis: &mut dyn Read,
        detect_context: &mut StreamingDetectContext,
    ) -> io::Result<Option<MediaType>> {
        let tmp = detect_context.get_or_insert_with(TmpPatterns::new);
        Ok(tmp.update(zae.get_name()).then(ipa))
    }

    fn streaming_detect_final(
        &self,
        detect_context: &mut StreamingDetectContext,
    ) -> Option<MediaType> {
        let tmp = detect_context.get::<TmpPatterns>()?;
        if tmp.0.is_empty() {
            return Some(ipa());
        }
        detect_context.remove::<TmpPatterns>();
        None
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.detect.zip.IPADetector"
    }
}
