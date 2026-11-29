// SPDX-License-Identifier: Apache-2.0

//! Port of `EncodingProbeCacheTest`.

use std::sync::Arc;

use tika_core::detect::EncodingProbeCache;

// Java: EncodingProbeCacheTest#kindIsPartOfTheKey
#[test]
fn kind_is_part_of_the_key() {
    let mut cache = EncodingProbeCache::new();
    let probe = Arc::new(vec![b'a']);
    cache.put_kind(Arc::clone(&probe), "evidence", 16384, 524288);
    assert!(Arc::ptr_eq(
        &probe,
        &cache.get_kind("evidence", 16384, 524288).unwrap()
    ));
    assert!(cache.get(16384, 524288).is_none());
    assert!(cache.get_kind("evidence", 16384, 1024).is_none());
    cache.put(Arc::clone(&probe), 16384, 524288);
    assert!(Arc::ptr_eq(
        &probe,
        &cache
            .get_kind(EncodingProbeCache::PREFIX, 16384, 524288)
            .unwrap()
    ));
    assert!(cache.get_kind("evidence", 16384, 524288).is_none());
}
