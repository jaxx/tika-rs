// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.quality`: scoring text for how much it looks
//! like natural language, and picking the cleaner of two decodings.
//! tika-core has the interface and its results; detectors come from other
//! modules.

use std::fmt;

use crate::java::java_format_fixed;

/// `TextQualityDetector`: scores text and arbitrates between two
/// candidates (two charset decodings of the same bytes, say).
/// Implementations are immutable and thread-safe once built.
pub trait TextQualityDetector: Send + Sync {
    /// `score(text)`: see [`TextQualityScore::is_unknown`] for empty text
    /// or a script the model does not cover.
    fn score(&self, text: &str) -> TextQualityScore;

    /// `compare(labelA, candidateA, labelB, candidateB)`: which candidate
    /// is the cleaner text.
    fn compare(
        &self,
        label_a: &str,
        candidate_a: &str,
        label_b: &str,
        candidate_b: &str,
    ) -> TextQualityComparison;
}

/// Java `%.3f` of a float (widened to double).
fn f3(v: f32) -> String {
    java_format_fixed(f64::from(v), 3)
}

/// `TextQualityScore`.
#[derive(Debug, Clone)]
pub struct TextQualityScore {
    z_score: f32,
    p_clean: f32,
    ci_low: f32,
    ci_high: f32,
    dominant_script: Option<String>,
    coverage: f32,
}

impl TextQualityScore {
    /// `UNKNOWN`: the z-score when scoring could not run.
    pub const UNKNOWN: f32 = f32::NAN;

    /// `new TextQualityScore(zScore, pClean, ciLow, ciHigh,
    /// dominantScript)`: coverage not reported (NaN).
    pub fn new(
        z_score: f32,
        p_clean: f32,
        ci_low: f32,
        ci_high: f32,
        dominant_script: Option<&str>,
    ) -> Self {
        Self::with_coverage(z_score, p_clean, ci_low, ci_high, dominant_script, f32::NAN)
    }

    /// `new TextQualityScore(..., coverage)`.
    pub fn with_coverage(
        z_score: f32,
        p_clean: f32,
        ci_low: f32,
        ci_high: f32,
        dominant_script: Option<&str>,
        coverage: f32,
    ) -> Self {
        TextQualityScore {
            z_score,
            p_clean,
            ci_low,
            ci_high,
            dominant_script: dominant_script.map(str::to_string),
            coverage,
        }
    }

    /// `getZScore()`: 0 is average clean text; negative is worse.
    pub fn get_z_score(&self) -> f32 {
        self.z_score
    }

    /// `getPClean()`: the probability, 0 to 1, that the text is clean.
    pub fn get_p_clean(&self) -> f32 {
        self.p_clean
    }

    /// `getCiLow()`: the lower bound of the z-score's 95% interval.
    pub fn get_ci_low(&self) -> f32 {
        self.ci_low
    }

    /// `getCiHigh()`.
    pub fn get_ci_high(&self) -> f32 {
        self.ci_high
    }

    /// `getDominantScript()`: `LATIN`, `CYRILLIC`, ...
    pub fn get_dominant_script(&self) -> Option<&str> {
        self.dominant_script.as_deref()
    }

    /// `getCoverage()`: the share of the text the model covers; NaN when
    /// the text had nothing to score or the detector does not say.
    pub fn get_coverage(&self) -> f32 {
        self.coverage
    }

    /// `isUnmodeled()`: something to score, but none of it modelled.
    pub fn is_unmodeled(&self) -> bool {
        self.coverage == 0.0
    }

    /// `isUnknown()`: scoring could not run.
    pub fn is_unknown(&self) -> bool {
        self.z_score.is_nan()
    }
}

impl fmt::Display for TextQualityScore {
    /// `toString()`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let script = self.dominant_script.as_deref().unwrap_or("null");
        if self.is_unknown() {
            return write!(f, "TextQualityScore[UNKNOWN script={script}]");
        }
        write!(
            f,
            "TextQualityScore[z={} p={} ci=({},{}) script={script} coverage={}]",
            f3(self.z_score),
            f3(self.p_clean),
            f3(self.ci_low),
            f3(self.ci_high),
            f3(self.coverage)
        )
    }
}

/// `TextQualityComparison`: which of two candidates is the cleaner text.
#[derive(Debug, Clone)]
pub struct TextQualityComparison {
    winner: String,
    delta: f32,
    score_a: TextQualityScore,
    score_b: TextQualityScore,
    label_a: String,
    label_b: String,
}

impl TextQualityComparison {
    /// `new TextQualityComparison(winner, delta, scoreA, scoreB, labelA,
    /// labelB)`.
    pub fn new(
        winner: &str,
        delta: f32,
        score_a: TextQualityScore,
        score_b: TextQualityScore,
        label_a: &str,
        label_b: &str,
    ) -> Self {
        TextQualityComparison {
            winner: winner.to_string(),
            delta,
            score_a,
            score_b,
            label_a: label_a.to_string(),
            label_b: label_b.to_string(),
        }
    }

    /// `winner()`: the cleaner candidate's label.
    pub fn winner(&self) -> &str {
        &self.winner
    }

    /// `delta()`: the z-scores' absolute difference; over 1 is a useful
    /// signal, over 3 confident.
    pub fn delta(&self) -> f32 {
        self.delta
    }

    pub fn score_a(&self) -> &TextQualityScore {
        &self.score_a
    }

    pub fn score_b(&self) -> &TextQualityScore {
        &self.score_b
    }

    pub fn label_a(&self) -> &str {
        &self.label_a
    }

    pub fn label_b(&self) -> &str {
        &self.label_b
    }
}

impl fmt::Display for TextQualityComparison {
    /// `toString()`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "TextQualityComparison[winner={} delta={} A={}({}) B={}({})]",
            self.winner,
            f3(self.delta),
            self.label_a,
            self.score_a,
            self.label_b,
            self.score_b
        )
    }
}
