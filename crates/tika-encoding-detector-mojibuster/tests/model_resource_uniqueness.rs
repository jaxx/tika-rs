// SPDX-License-Identifier: Apache-2.0

//! Port of `ModelResourceUniquenessTest`. The model is compiled in
//! (`include_bytes!`), so no classpath copy can shadow it;
//! `modelResourceIsUnique` is n/a. What remains is that the compiled-in
//! bytes are the model file's.

use tika_encoding_detector_mojibuster::hashed_ngram_encoding_detector::DEFAULT_MODEL;

// Java: ModelResourceUniquenessTest#defaultResourceConstantPointsAtTheModel
#[test]
fn default_resource_constant_points_at_the_model() {
    let on_disk =
        std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/src/hashed-ngram.hng")).unwrap();
    assert_eq!(on_disk, DEFAULT_MODEL);
}
