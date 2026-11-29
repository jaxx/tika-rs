// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.EncodingDetectorContext` and
//! `EncodingProbeCache`.

use std::fmt;
use std::sync::{Arc, Mutex};

use crate::detect::encoding_detector::{EncodingResult, ResultType};
use crate::java::nio::charset::Charset;
use crate::parser::ParseContext;

/// `EncodingProbeCache`: the leading bytes one detection read, shared by
/// the detectors of the chain, keyed by how they were read.
#[derive(Debug, Clone, Default)]
pub struct EncodingProbeCache {
    probe: Option<Arc<Vec<u8>>>,
    kind: String,
    content_target: i32,
    raw_cap: i32,
}

impl EncodingProbeCache {
    /// The kind of the plain leading-bytes probe.
    pub const PREFIX: &'static str = "prefix";

    pub fn new() -> Self {
        EncodingProbeCache {
            probe: None,
            kind: String::new(),
            content_target: -1,
            raw_cap: -1,
        }
    }

    /// `get(kind, contentTarget, rawCap)`: the probe stored with these
    /// parameters.
    pub fn get_kind(&self, kind: &str, content_target: i32, raw_cap: i32) -> Option<Arc<Vec<u8>>> {
        match &self.probe {
            Some(p)
                if self.kind == kind
                    && self.content_target == content_target
                    && self.raw_cap == raw_cap =>
            {
                Some(Arc::clone(p))
            }
            _ => None,
        }
    }

    /// `put(probe, kind, contentTarget, rawCap)`.
    pub fn put_kind(&mut self, probe: Arc<Vec<u8>>, kind: &str, content_target: i32, raw_cap: i32) {
        self.probe = Some(probe);
        self.kind = kind.to_string();
        self.content_target = content_target;
        self.raw_cap = raw_cap;
    }

    /// `get(contentTarget, rawCap)`: a [`PREFIX`](Self::PREFIX) probe.
    pub fn get(&self, content_target: i32, raw_cap: i32) -> Option<Arc<Vec<u8>>> {
        self.get_kind(Self::PREFIX, content_target, raw_cap)
    }

    /// `put(probe, contentTarget, rawCap)`: a [`PREFIX`](Self::PREFIX) probe.
    pub fn put(&mut self, probe: Arc<Vec<u8>>, content_target: i32, raw_cap: i32) {
        self.put_kind(probe, Self::PREFIX, content_target, raw_cap);
    }
}

/// `EncodingDetectorContext.Result`: one detector's ranked candidates.
#[derive(Debug, Clone, PartialEq)]
pub struct DetectorResult {
    encoding_results: Vec<EncodingResult>,
    detector_name: String,
}

impl DetectorResult {
    /// A non-empty list of candidates (Java fails on an empty one when it
    /// is read; here when it is made).
    pub fn new(encoding_results: Vec<EncodingResult>, detector_name: &str) -> Self {
        assert!(!encoding_results.is_empty(), "no encoding results");
        DetectorResult {
            encoding_results,
            detector_name: detector_name.to_string(),
        }
    }

    pub fn get_encoding_results(&self) -> &[EncodingResult] {
        &self.encoding_results
    }

    /// The top candidate's charset.
    pub fn get_charset(&self) -> Charset {
        self.encoding_results[0].get_charset()
    }

    pub fn get_confidence(&self) -> f32 {
        self.encoding_results[0].get_confidence()
    }

    pub fn get_result_type(&self) -> ResultType {
        self.encoding_results[0].get_result_type()
    }

    pub fn get_detector_name(&self) -> &str {
        &self.detector_name
    }
}

impl fmt::Display for DetectorResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}={}", self.detector_name, self.encoding_results[0])
    }
}

/// `EncodingDetectorContext`: what the base detectors of a composite
/// found, for its meta detector to arbitrate. In the [`ParseContext`] as a
/// [`SharedEncodingDetectorContext`] while the composite detects.
#[derive(Debug, Clone, Default)]
pub struct EncodingDetectorContext {
    results: Vec<DetectorResult>,
    probe_cache: EncodingProbeCache,
    arbitration_info: Option<String>,
}

/// How a detection's [`EncodingDetectorContext`] sits in the
/// [`ParseContext`] (Java: the object itself, shared by reference).
pub type SharedEncodingDetectorContext = Mutex<EncodingDetectorContext>;

impl EncodingDetectorContext {
    pub fn new() -> Self {
        EncodingDetectorContext {
            results: Vec::new(),
            probe_cache: EncodingProbeCache::new(),
            arbitration_info: None,
        }
    }

    /// `parseContext.get(EncodingDetectorContext.class)`.
    pub fn from_parse_context(
        context: &ParseContext,
    ) -> Option<Arc<SharedEncodingDetectorContext>> {
        context.get_arc::<SharedEncodingDetectorContext>()
    }

    pub fn get_probe_cache(&self) -> &EncodingProbeCache {
        &self.probe_cache
    }

    pub fn get_probe_cache_mut(&mut self) -> &mut EncodingProbeCache {
        &mut self.probe_cache
    }

    /// `addResult`: an empty list is ignored.
    pub fn add_result(&mut self, encoding_results: Vec<EncodingResult>, detector_name: &str) {
        if !encoding_results.is_empty() {
            self.results
                .push(DetectorResult::new(encoding_results, detector_name));
        }
    }

    /// Each detector's results, in detection order.
    pub fn get_results(&self) -> &[DetectorResult] {
        &self.results
    }

    /// `getUniqueCharsets()`: every candidate's charset, first seen first.
    pub fn get_unique_charsets(&self) -> Vec<Charset> {
        let mut charsets = Vec::new();
        for r in &self.results {
            for er in r.get_encoding_results() {
                if !charsets.contains(&er.get_charset()) {
                    charsets.push(er.get_charset());
                }
            }
        }
        charsets
    }

    /// `getTopConfidenceFor(charset)`: the highest confidence any detector
    /// gave `charset`, `0` if none did.
    pub fn get_top_confidence_for(&self, charset: Charset) -> f32 {
        let mut best = 0f32;
        for r in &self.results {
            for er in r.get_encoding_results() {
                if er.get_charset() == charset && er.get_confidence() > best {
                    best = er.get_confidence();
                }
            }
        }
        best
    }

    /// Set by the meta detector: how it decided (`unanimous`, `scored`, ...).
    pub fn set_arbitration_info(&mut self, info: Option<String>) {
        self.arbitration_info = info;
    }

    pub fn get_arbitration_info(&self) -> Option<&str> {
        self.arbitration_info.as_deref()
    }
}
