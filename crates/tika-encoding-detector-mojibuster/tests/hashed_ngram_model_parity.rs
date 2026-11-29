// SPDX-License-Identifier: Apache-2.0

//! Port of `HashedNgramModelParityTest`: the bundled model's logits
//! match the training-side reference scorer (`hashed-ngram-parity.tsv`).

mod common;

use common::*;
use md5::{Digest, Md5};
use tika_encoding_detector_mojibuster::hashed_ngram_encoding_detector::{
    DEFAULT_MODEL, DEFAULT_MODEL_PROVENANCE, default_model,
};
use tika_encoding_detector_mojibuster::hashed_ngram_model::HashedNgramModel;

const FIXTURE: &str = include_str!("fixtures/hashed-ngram-parity.tsv");
const TOLERANCE: f32 = 1e-4;

struct Case {
    name: &'static str,
    probe: Vec<u8>,
    /// `None`: the model abstains
    expected: Option<Vec<f32>>,
}

fn fixture() -> (&'static str, Vec<Case>) {
    let mut md5 = "";
    let mut cases = Vec::new();
    for line in FIXTURE.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let t: Vec<&str> = line.split('\t').collect();
        if t[0] == "model-md5" {
            md5 = t[1];
            continue;
        }
        cases.push(Case {
            name: t[0],
            probe: unhex(t[1]),
            expected: (t[2] != "abstain")
                .then(|| t[2].split(',').map(|v| v.parse().unwrap()).collect()),
        });
    }
    (md5, cases)
}

fn max_diff(case: &Case) -> f32 {
    let model = default_model();
    let mut out = vec![0f32; model.num_classes()];
    model.logits(&case.probe, 0, case.probe.len(), &mut out);
    let exp = case.expected.as_ref().unwrap();
    out.iter()
        .zip(exp)
        .map(|(a, b)| (a - b).abs())
        .fold(0f32, f32::max)
}

// Java: HashedNgramModelParityTest#fixtureMatchesBundledModel
#[test]
fn fixture_matches_bundled_model() {
    let md5 = hex(&Md5::digest(DEFAULT_MODEL)).to_lowercase();
    assert_eq!(fixture().0, md5, "model changed: regenerate the fixture");
}

// Java: HashedNgramModelParityTest#provenanceMatchesBundledModel
#[test]
fn provenance_matches_bundled_model() {
    let recorded = DEFAULT_MODEL_PROVENANCE
        .split('\n')
        .filter_map(|l| l.strip_prefix("model_sha256\t"))
        .map(str::trim)
        .next_back();
    assert_eq!(
        Some(sha256_hex(DEFAULT_MODEL).to_lowercase().as_str()),
        recorded,
        "hashed-ngram.hng changed without its provenance"
    );
}

// Java: HashedNgramModelParityTest#logitsMatchReference
#[test]
fn logits_match_reference() {
    let model = default_model();
    let (_, cases) = fixture();
    assert!(cases.len() >= 10);
    let mut out = vec![0f32; model.num_classes()];
    for case in &cases {
        let scored = model.logits(&case.probe, 0, case.probe.len(), &mut out);
        let Some(exp) = &case.expected else {
            assert!(!scored, "{}", case.name);
            continue;
        };
        assert!(scored, "{}", case.name);
        assert_eq!(exp.len(), out.len());
        for (c, (&e, &o)) in exp.iter().zip(&out).enumerate() {
            assert!(
                (e - o).abs() <= TOLERANCE,
                "{} class {c}: {e} vs {o}",
                case.name
            );
        }
    }
}

// Java: HashedNgramModelParityTest#concurrentScoringIsIsolated
#[test]
fn concurrent_scoring_is_isolated() {
    let (_, cases) = fixture();
    let cases = &cases;
    std::thread::scope(|s| {
        let workers: Vec<_> = (0..4)
            .map(|w| {
                s.spawn(move || {
                    (0..100)
                        .map(|k| max_diff(&cases[1 + (4 * k + w) % (cases.len() - 1)]))
                        .fold(0f32, f32::max)
                })
            })
            .collect();
        for w in workers {
            assert!(w.join().unwrap() <= TOLERANCE);
        }
    });
}

// Java: HashedNgramModelParityTest#truncatedModelRejected
#[test]
fn truncated_model_rejected() {
    let cut = &DEFAULT_MODEL[..DEFAULT_MODEL.len() - 1];
    assert!(HashedNgramModel::from_bytes(cut).is_err());
    let mut bad_magic = DEFAULT_MODEL.to_vec();
    bad_magic[3] = b'1';
    assert!(HashedNgramModel::from_bytes(&bad_magic).is_err());
}
