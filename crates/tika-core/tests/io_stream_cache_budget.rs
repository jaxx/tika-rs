// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/io/StreamCacheBudgetTest.java`.

mod common;

use std::sync::Arc;

use common::{Probe, read_all};
use tika_core::io::{CacheMemoryBudget, StreamCache, TemporaryResources, TikaInputStream};
use tika_core::java::io::ByteArrayInputStream;
use tika_core::metadata::Metadata;

const THRESHOLD: usize = 1024;

/// Java's `tmp` field, closed in `@AfterEach`.
struct Fixture {
    tmp: TemporaryResources,
}

impl Fixture {
    fn new() -> Self {
        Fixture {
            tmp: TemporaryResources::new(),
        }
    }
    fn cache(&self, budget: Option<&Arc<CacheMemoryBudget>>) -> StreamCache {
        StreamCache::with_threshold(&self.tmp, None, THRESHOLD, budget.cloned())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.tmp.close().unwrap();
    }
}

fn append(cache: &StreamCache, n: usize) {
    cache.append(&vec![0u8; n]).unwrap();
}

// Java: StreamCacheBudgetTest#testNoBudgetSpillsAtThreshold
#[test]
fn test_no_budget_spills_at_threshold() {
    let f = Fixture::new();
    let cache = f.cache(None);
    append(&cache, THRESHOLD);
    assert!(!cache.is_file_backed());
    append(&cache, 1);
    assert!(cache.is_file_backed());
    cache.close().unwrap();
}

// Java: StreamCacheBudgetTest#testBudgetAllowsGrowthPastThreshold
#[test]
fn test_budget_allows_growth_past_threshold() {
    let f = Fixture::new();
    let budget = Arc::new(CacheMemoryBudget::new(1024 * 1024));
    let cache = f.cache(Some(&budget));
    append(&cache, 10 * THRESHOLD);
    assert!(!cache.is_file_backed());
    // the channel must be closed: an open channel pins the reservation past cache close
    let channel = cache.get_in_memory_seekable_byte_channel();
    assert!(channel.is_some());
    channel.unwrap().close();
    assert!(
        budget.reserved_bytes() >= 9 * THRESHOLD as i64,
        "capacity beyond the threshold is reserved"
    );
    cache.close().unwrap();
    assert_eq!(
        0,
        budget.reserved_bytes(),
        "close() releases the reservation"
    );
}

// Java: StreamCacheBudgetTest#testUpToThresholdNeverTouchesBudget
#[test]
fn test_up_to_threshold_never_touches_budget() {
    let f = Fixture::new();
    let budget = Arc::new(CacheMemoryBudget::new(1));
    let cache = f.cache(Some(&budget));
    // an exhausted/tiny budget must not force sub-threshold content to disk
    append(&cache, THRESHOLD);
    assert!(!cache.is_file_backed());
    assert_eq!(0, budget.reserved_bytes());
    cache.close().unwrap();
}

// Java: StreamCacheBudgetTest#testBudgetExhaustedSpillsAndReleases
#[test]
fn test_budget_exhausted_spills_and_releases() {
    let f = Fixture::new();
    let budget = Arc::new(CacheMemoryBudget::new(2048));
    let cache = f.cache(Some(&budget));
    append(&cache, 100 * THRESHOLD);
    assert!(cache.is_file_backed());
    assert_eq!(0, budget.reserved_bytes(), "spill returns the reservation");
    assert!(cache.get_in_memory_seekable_byte_channel().is_none());
    assert_eq!(100 * THRESHOLD as i64, cache.size());
    cache.close().unwrap();
}

// Java: StreamCacheBudgetTest#testTwoCachesShareBudget
#[test]
fn test_two_caches_share_budget() {
    let f = Fixture::new();
    let budget = Arc::new(CacheMemoryBudget::new(8 * THRESHOLD as i64));
    let first = f.cache(Some(&budget));
    let second = f.cache(Some(&budget));
    append(&first, 8 * THRESHOLD);
    assert!(!first.is_file_backed());
    // the pool is (mostly) consumed; the second cache must spill past its threshold
    append(&second, 100 * THRESHOLD);
    assert!(second.is_file_backed());
    first.close().unwrap();
    // after the first cache releases, a third can grow again
    let third = f.cache(Some(&budget));
    append(&third, 4 * THRESHOLD);
    assert!(!third.is_file_backed());
    third.close().unwrap();
    second.close().unwrap();
}

// Java: StreamCacheBudgetTest#testReadBackIntact
#[test]
fn test_read_back_intact() {
    let f = Fixture::new();
    let budget = Arc::new(CacheMemoryBudget::new(1024 * 1024));
    let cache = f.cache(Some(&budget));
    let data: Vec<u8> = (0..5000).map(|i| i as u8).collect();
    cache.append(&data).unwrap();
    let mut out = vec![0u8; data.len()];
    assert_eq!(Some(data.len()), cache.read_at_into(0, &mut out).unwrap());
    assert_eq!(data, out);
    cache.close().unwrap();
}

// Java: StreamCacheBudgetTest#testChannelOutlivingCacheHoldsReservation
#[test]
fn test_channel_outliving_cache_holds_reservation() {
    let f = Fixture::new();
    let budget = Arc::new(CacheMemoryBudget::new(1024 * 1024));
    let cache = f.cache(Some(&budget));
    append(&cache, 10 * THRESHOLD);
    let channel = cache.get_in_memory_seekable_byte_channel().unwrap();
    cache.close().unwrap();
    assert!(
        budget.reserved_bytes() > 0,
        "reservation must be held while a channel still pins the buffer"
    );
    channel.close();
    assert_eq!(0, budget.reserved_bytes(), "last channel close releases");
    channel.close(); // idempotent: no double-release
    assert_eq!(0, budget.reserved_bytes());
}

// Java: StreamCacheBudgetTest#testUseAfterCloseThrows
#[test]
fn test_use_after_close_throws() {
    let f = Fixture::new();
    let cache = f.cache(None);
    append(&cache, 10);
    cache.close().unwrap();
    assert!(cache.append(&[0]).is_err());
    assert!(cache.to_file().is_err());
    assert!(cache.get_in_memory_seekable_byte_channel().is_none());
}

// Java: StreamCacheBudgetTest#testHasFileAfterInternalCacheSpill
#[test]
fn test_has_file_after_internal_cache_spill() {
    // no budget => StreamCache's 1MB per-object threshold applies
    let big = vec![0u8; 3 * 1024 * 1024];
    let resources = TemporaryResources::new();
    let mut tis = TikaInputStream::from_stream(
        ByteArrayInputStream::new(big.clone()),
        Some(resources.clone()),
        Some(&Metadata::new()),
    );
    assert!(!tis.has_file(), "nothing read yet, nothing spilled");
    tis.enable_rewind_with(None).unwrap();
    let c = tis.get_seekable_byte_channel().unwrap();
    assert_eq!(big.len() as u64, c.size().unwrap());
    c.close();
    assert!(
        tis.has_file(),
        "cache spilled to disk; has_file() must report it"
    );
    assert_eq!(
        big.len() as u64,
        std::fs::metadata(tis.get_path().unwrap()).unwrap().len()
    );
    resources.close().unwrap();
}

// Java: StreamCacheBudgetTest#testHasFileStaysFalseWhenCacheKeepsContentInMemory
#[test]
fn test_has_file_stays_false_when_cache_keeps_content_in_memory() {
    let small = vec![0u8; 1024];
    let resources = TemporaryResources::new();
    let mut tis = TikaInputStream::from_stream(
        ByteArrayInputStream::new(small.clone()),
        Some(resources.clone()),
        Some(&Metadata::new()),
    );
    tis.enable_rewind_with(None).unwrap();
    let c = tis.get_seekable_byte_channel().unwrap();
    assert_eq!(small.len() as u64, c.size().unwrap());
    c.close();
    assert!(!tis.has_file(), "content fit in memory; no file exists");
    resources.close().unwrap();
}

// Java: StreamCacheBudgetTest#testThrowingSourceCloseStillReleasesBudget
// Java's source throws an unchecked IllegalStateException; here an `Err`.
#[test]
fn test_throwing_source_close_still_releases_budget() {
    let data = vec![0u8; 2 * 1024 * 1024];
    let source = Probe::failing_close(data.clone(), "fetcher abort");
    let budget = Arc::new(CacheMemoryBudget::new(64 * 1024 * 1024));
    let mut tis = TikaInputStream::from_stream(
        source,
        Some(TemporaryResources::new()),
        Some(&Metadata::new()),
    );
    tis.enable_rewind_with(Some(budget.clone())).unwrap();
    assert_eq!(data.len(), read_all(&mut tis).unwrap().len());
    assert!(
        budget.reserved_bytes() > 0,
        "over-threshold content is charged"
    );
    let err = tika_core::java::io::InputStream::close(&mut tis).unwrap_err();
    assert_eq!("fetcher abort", err.to_string());
    assert_eq!(
        0,
        budget.reserved_bytes(),
        "cache closed despite the throwing source"
    );
}
