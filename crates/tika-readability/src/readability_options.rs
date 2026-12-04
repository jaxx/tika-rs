// SPDX-License-Identifier: Apache-2.0

//! Port of `ReadabilityOptions.java`: Readability.js's constructor options.
//! Zero means "use the default".

use regex::Regex;

/// Readability's options, built with chained setters.
#[derive(Debug, Clone)]
pub struct ReadabilityOptions {
    max_elems_to_parse: usize,
    max_text_scanned: u64,
    nb_top_candidates: usize,
    char_threshold: usize,
    classes_to_preserve: Vec<String>,
    keep_classes: bool,
    disable_json_ld: bool,
    allowed_video_regex: Option<Regex>,
    link_density_modifier: f64,
    document_uri: Option<String>,
}

impl ReadabilityOptions {
    pub const DEFAULT_MAX_ELEMS_TO_PARSE: usize = 0;
    pub const DEFAULT_N_TOP_CANDIDATES: usize = 5;
    pub const DEFAULT_CHAR_THRESHOLD: usize = 500;

    pub fn new() -> Self {
        ReadabilityOptions {
            max_elems_to_parse: Self::DEFAULT_MAX_ELEMS_TO_PARSE,
            max_text_scanned: 0,
            nb_top_candidates: Self::DEFAULT_N_TOP_CANDIDATES,
            char_threshold: Self::DEFAULT_CHAR_THRESHOLD,
            classes_to_preserve: Vec::new(),
            keep_classes: false,
            disable_json_ld: false,
            allowed_video_regex: None,
            link_density_modifier: 0.0,
            document_uri: None,
        }
    }

    /// Fail instead of parsing a document with more elements than this; 0
    /// for no limit.
    pub fn max_elems_to_parse(mut self, v: usize) -> Self {
        self.max_elems_to_parse = v;
        self
    }

    /// Fail once the text read across all scoring passes exceeds this many
    /// characters (UTF-16 units, as Java counts); 0 for no limit. Not in
    /// upstream: cost grows with element count times nesting depth, which
    /// [`Self::max_elems_to_parse`] cannot bound.
    pub fn max_text_scanned(mut self, v: u64) -> Self {
        self.max_text_scanned = v;
        self
    }

    pub fn nb_top_candidates(mut self, v: usize) -> Self {
        self.nb_top_candidates = if v > 0 {
            v
        } else {
            Self::DEFAULT_N_TOP_CANDIDATES
        };
        self
    }

    /// Minimum article length in characters before the extraction is
    /// accepted.
    pub fn char_threshold(mut self, v: usize) -> Self {
        self.char_threshold = if v > 0 {
            v
        } else {
            Self::DEFAULT_CHAR_THRESHOLD
        };
        self
    }

    pub fn classes_to_preserve(mut self, v: &[&str]) -> Self {
        self.classes_to_preserve = v.iter().map(|s| s.to_string()).collect();
        self
    }

    pub fn keep_classes(mut self, v: bool) -> Self {
        self.keep_classes = v;
        self
    }

    pub fn disable_json_ld(mut self, v: bool) -> Self {
        self.disable_json_ld = v;
        self
    }

    /// Embeds whose attributes match this survive cleaning; defaults to
    /// common video hosts.
    pub fn allowed_video_regex(mut self, v: Regex) -> Self {
        self.allowed_video_regex = Some(v);
        self
    }

    pub fn link_density_modifier(mut self, v: f64) -> Self {
        self.link_density_modifier = v;
        self
    }

    /// The URI relative links resolve against; defaults to the document's
    /// location.
    pub fn document_uri(mut self, v: Option<&str>) -> Self {
        self.document_uri = v.map(str::to_string);
        self
    }

    pub(crate) fn get_max_elems_to_parse(&self) -> usize {
        self.max_elems_to_parse
    }

    pub(crate) fn get_max_text_scanned(&self) -> u64 {
        self.max_text_scanned
    }

    pub(crate) fn get_nb_top_candidates(&self) -> usize {
        self.nb_top_candidates
    }

    pub(crate) fn get_char_threshold(&self) -> usize {
        self.char_threshold
    }

    pub(crate) fn get_classes_to_preserve(&self) -> &[String] {
        &self.classes_to_preserve
    }

    pub(crate) fn is_keep_classes(&self) -> bool {
        self.keep_classes
    }

    pub(crate) fn is_disable_json_ld(&self) -> bool {
        self.disable_json_ld
    }

    pub(crate) fn get_allowed_video_regex(&self) -> Option<&Regex> {
        self.allowed_video_regex.as_ref()
    }

    pub(crate) fn get_link_density_modifier(&self) -> f64 {
        self.link_density_modifier
    }

    pub(crate) fn get_document_uri(&self) -> Option<&str> {
        self.document_uri.as_deref()
    }
}

impl Default for ReadabilityOptions {
    fn default() -> Self {
        Self::new()
    }
}
