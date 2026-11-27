// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.NameDetector`.

use std::io;

use regex::Regex;

use crate::detect::Detector;
use crate::io::TikaInputStream;
use crate::java::java_trim;
use crate::java::net::url_decode;
use crate::metadata::{Metadata, tika_core_properties};
use crate::mime::{MediaType, OCTET_STREAM};
use crate::parser::ParseContext;

/// Detection by resource name against name patterns, tried in order; a
/// pattern must match the whole name (Java `Matcher.matches`).
#[derive(Debug, Clone)]
pub struct NameDetector {
    patterns: Vec<(Regex, MediaType)>,
}

impl NameDetector {
    /// `new NameDetector(Map<Pattern, MediaType>)`. The patterns are Rust
    /// regexes (anchored here to the whole name); the first match wins.
    pub fn new(patterns: Vec<(Regex, MediaType)>) -> Self {
        let patterns = patterns
            .into_iter()
            .map(|(re, t)| {
                let whole = Regex::new(&format!(r"\A(?:{})\z", re.as_str()))
                    .expect("an anchored valid regex is valid");
                (whole, t)
            })
            .collect();
        NameDetector { patterns }
    }

    /// The name with any URL query, leading path, fragment after the
    /// extension and `%` encoding removed, then trimmed.
    fn clean(name: &str) -> String {
        // If the name is a URL, skip the trailing query
        let mut name = name.split('?').next().unwrap_or("");
        // If the name is a URL or a path, skip all but the last component
        if let Some(slash) = name.rfind('/') {
            name = &name[slash + 1..];
        }
        if let Some(backslash) = name.rfind('\\') {
            name = &name[backslash + 1..];
        }
        // Strip any fragments from the end, but only ones after the extension
        if let Some(hash) = name.rfind('#')
            && name.rfind('.').is_none_or(|dot| hash > dot)
        {
            name = &name[..hash];
        }
        // Decode any potential URL encoding (a malformed escape panics, as
        // Java's URLDecoder throws IllegalArgumentException)
        let decoded;
        if name.contains('%') {
            decoded = url_decode(name);
            name = &decoded;
        }
        java_trim(name).to_string()
    }
}

impl Detector for NameDetector {
    /// `tis` and `context` are ignored.
    fn detect(
        &self,
        _tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        _context: &ParseContext,
    ) -> io::Result<MediaType> {
        if let Some(name) = metadata.get(&*tika_core_properties::RESOURCE_NAME_KEY) {
            let name = Self::clean(name);
            if !name.is_empty()
                && let Some((_, t)) = self.patterns.iter().find(|(re, _)| re.is_match(&name))
            {
                return Ok(t.clone());
            }
        }
        Ok(OCTET_STREAM.clone())
    }
}
