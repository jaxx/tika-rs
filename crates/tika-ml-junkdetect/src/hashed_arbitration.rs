// SPDX-License-Identifier: Apache-2.0

//! Port of `HashedArbitration`: the hashed model's charset decision over the
//! junk filter's candidates. The champion is the decode with the highest
//! [`pair_value`](HashedJunkModel::pair_value). When its
//! [`pairwise_logit`](HashedJunkModel::pairwise_logit) over the best decode
//! with different text is below the deferral threshold, the structural
//! anchor wins, else the declared one, else the champion.

use std::collections::HashMap;

use indexmap::IndexMap;
use tika_core::java::nio::charset::Charset;

use crate::hashed_junk_model::{Features, HashedJunkModel};
use crate::junk_filter_encoding_detector::Candidates;

/// `decide(model, candidates)`.
pub fn decide_candidates(model: &HashedJunkModel, candidates: &Candidates) -> Decision {
    decide(
        model,
        candidates.get_texts(),
        candidates.get_structural(),
        candidates.get_declared(),
    )
}

/// `decide(model, texts, structural, declared)`: `texts` is the cleaned
/// decode per charset, in candidate order (ties go to the first). Panics
/// (Java `IllegalArgumentException`) when `texts` is empty.
pub fn decide(
    model: &HashedJunkModel,
    texts: &IndexMap<Charset, String>,
    structural: Option<Charset>,
    mut declared: Option<Charset>,
) -> Decision {
    assert!(!texts.is_empty(), "no candidates");
    // features once per distinct text: candidates often share a decode
    let mut feats: HashMap<&str, Features> = HashMap::new();
    let mut champion: Option<(Charset, &str)> = None;
    let mut best = f64::NEG_INFINITY;
    for (&cs, text) in texts {
        let f = feats
            .entry(text.as_str())
            .or_insert_with(|| model.features(text));
        let v = model.features_pair_value(f);
        if champion.is_none() || v > best {
            best = v;
            champion = Some((cs, text.as_str()));
        }
    }
    let (champion, champion_text) = champion.expect("non-empty");
    let mut runner_text: Option<&str> = None;
    let mut runner = f64::NEG_INFINITY;
    for t in texts.values() {
        if t != champion_text {
            let v = model.features_pair_value(&feats[t.as_str()]);
            if runner_text.is_none() || v > runner {
                runner = v;
                runner_text = Some(t);
            }
        }
    }
    let mut logit = f64::NAN;
    let mut difference = 0;
    if let Some(rt) = runner_text {
        (logit, difference) =
            model.pairwise_logit_and_difference(&feats[champion_text], &feats[rt]);
    }
    // a declaration whose decode has more replacement characters than the
    // champion's is a failed decode, not an anchor
    if let Some(d) = declared
        && let Some(t) = texts.get(&d)
        && replacements(t) > replacements(champion_text)
    {
        declared = None;
    }
    Decision {
        champion,
        logit,
        difference,
        anchor: structural.or(declared),
        threshold: f64::from(model.get_defer_threshold()),
    }
}

fn replacements(s: &str) -> usize {
    s.chars().filter(|&c| c == '\u{FFFD}').count()
}

/// `HashedArbitration.Decision`: the champion, its margin, and the anchor
/// it yields to on a thin margin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Decision {
    champion: Charset,
    logit: f64,
    difference: i64,
    anchor: Option<Charset>,
    threshold: f64,
}

impl Decision {
    pub fn get_champion(&self) -> Charset {
        self.champion
    }

    /// Champion over the runner-up; NaN when every candidate decodes to the
    /// same text.
    pub fn get_logit(&self) -> f64 {
        self.logit
    }

    /// N-grams the champion and the runner-up do not share.
    pub fn get_difference(&self) -> i64 {
        self.difference
    }

    /// Structural anchor, else declared, else `None`.
    pub fn get_anchor(&self) -> Option<Charset> {
        self.anchor
    }

    /// `pick()`: the pick under the model's own deferral threshold.
    pub fn pick(&self) -> Charset {
        self.pick_at(self.threshold)
    }

    /// `pick(deferThreshold)`: the anchor when the margin is thinner (a NaN
    /// margin never is).
    pub fn pick_at(&self, defer_threshold: f64) -> Charset {
        match self.anchor {
            Some(a) if self.logit < defer_threshold => a,
            _ => self.champion,
        }
    }

    /// `defers(deferThreshold)`.
    pub fn defers(&self, defer_threshold: f64) -> bool {
        self.pick_at(defer_threshold) != self.champion
    }
}
