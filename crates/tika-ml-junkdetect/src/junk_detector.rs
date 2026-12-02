// SPDX-License-Identifier: Apache-2.0

//! Port of `JunkDetector`: the bundled text-quality model, a
//! [`HashedJunkModel`] behind [`TextQualityDetector`].
//!
//! - [`score`](TextQualityDetector::score): the pointwise logit (positive =
//!   clean text) as the z-score, its sigmoid as pClean, the dominant script,
//!   and the share of letters in trained scripts as coverage. No interval
//!   estimate: ciLow = ciHigh = the logit. Unknown for empty text, text
//!   without letters (coverage NaN) and text with less than
//!   [`MIN_COVERAGE`] of its letters in trained scripts.
//! - [`compare`](TextQualityDetector::compare): which of two decodes of the
//!   same bytes is the real text, from the pairwise head; the delta is the
//!   magnitude of the pairwise logit.

use std::io;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use tika_core::quality::{TextQualityComparison, TextQualityDetector, TextQualityScore};

use crate::hashed_junk_model::HashedJunkModel;

/// `DEFAULT_MODEL_RESOURCE`: the bundled model's resource name in Java.
pub const DEFAULT_MODEL_RESOURCE: &str = "org/apache/tika/ml/junkdetect/junkdetect.bin";

/// The bundled model (`junkdetect.bin`).
pub const DEFAULT_MODEL: &[u8] = include_bytes!("junkdetect.bin");

/// The bundled model's provenance record (`junkdetect.bin.provenance`).
pub const DEFAULT_MODEL_PROVENANCE: &str = include_str!("junkdetect.bin.provenance");

/// `MIN_COVERAGE`: below this share of letters in trained scripts the
/// score is unknown (letters in untrained scripts drag it down).
pub const MIN_COVERAGE: f32 = 0.9;

/// The bundled model, read once and shared (a failed read is not cached).
static BUNDLED: OnceLock<Arc<HashedJunkModel>> = OnceLock::new();

/// `JunkDetector`: immutable and thread-safe.
#[derive(Debug, Clone)]
pub struct JunkDetector {
    model: Arc<HashedJunkModel>,
}

impl JunkDetector {
    /// `new JunkDetector(model)`.
    pub fn new(model: Arc<HashedJunkModel>) -> Self {
        JunkDetector { model }
    }

    /// `loadFromClasspath()`: the bundled model, read once and shared.
    pub fn load_from_classpath() -> io::Result<Self> {
        if let Some(m) = BUNDLED.get() {
            return Ok(Self::new(Arc::clone(m)));
        }
        let m = Arc::new(HashedJunkModel::load(DEFAULT_MODEL)?);
        Ok(Self::new(Arc::clone(BUNDLED.get_or_init(|| m))))
    }

    /// `loadFromPath(path)`.
    pub fn load_from_path(path: &Path) -> io::Result<Self> {
        Ok(Self::new(Arc::new(HashedJunkModel::load_path(path)?)))
    }

    /// `provider()` / the no-arg constructor: the bundled model; panics
    /// (Java `UncheckedIOException`) when it cannot be loaded.
    pub fn provider() -> Self {
        Self::load_from_classpath().expect("Failed to load bundled JunkDetector model")
    }

    /// `getModel()`.
    pub fn get_model(&self) -> &Arc<HashedJunkModel> {
        &self.model
    }
}

impl Default for JunkDetector {
    fn default() -> Self {
        Self::provider()
    }
}

impl TextQualityDetector for JunkDetector {
    fn score(&self, text: &str) -> TextQualityScore {
        const U: f32 = TextQualityScore::UNKNOWN;
        if text.is_empty() {
            return TextQualityScore::new(U, U, U, U, None);
        }
        let s = self.model.score(text);
        let script = s.get_dominant_script().map(|s| s.name());
        let coverage = s.get_coverage() as f32;
        // NaN fails too
        if coverage.is_nan() || coverage < MIN_COVERAGE {
            return TextQualityScore::with_coverage(U, U, U, U, script, coverage);
        }
        let z = s.get_logit() as f32;
        let p = (1.0 / (1.0 + (-s.get_logit()).exp())) as f32;
        TextQualityScore::with_coverage(z, p, z, z, script, coverage)
    }

    fn compare(
        &self,
        label_a: &str,
        candidate_a: &str,
        label_b: &str,
        candidate_b: &str,
    ) -> TextQualityComparison {
        let logit = self.model.pairwise_logit(candidate_a, candidate_b);
        TextQualityComparison::new(
            if logit >= 0.0 { label_a } else { label_b },
            logit.abs() as f32,
            self.score(candidate_a),
            self.score(candidate_b),
            label_a,
            label_b,
        )
    }
}
