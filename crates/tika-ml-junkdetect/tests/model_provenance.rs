// SPDX-License-Identifier: Apache-2.0

//! Port of `ModelProvenanceTest`: the bundled model ships with the
//! provenance record its trainer wrote.

mod common;

use common::sha256_hex;
use tika_ml_junkdetect::{DEFAULT_MODEL, DEFAULT_MODEL_PROVENANCE};

// Java: ModelProvenanceTest#provenanceMatchesBundledModel
#[test]
fn provenance_matches_bundled_model() {
    let recorded = DEFAULT_MODEL_PROVENANCE
        .split('\n')
        .filter_map(|line| line.strip_prefix("model_sha256\t"))
        .map(str::trim)
        .next_back();
    assert_eq!(
        Some(sha256_hex(DEFAULT_MODEL).as_str()),
        recorded,
        "junkdetect.bin changed without its provenance; retrain with train-junk-model.sh"
    );
}
