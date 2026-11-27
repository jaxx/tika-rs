// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/io/CacheMemoryBudgetTest.java`.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use common::panic_msg;
use tika_core::io::CacheMemoryBudget;

// Java: CacheMemoryBudgetTest#testCtorRejectsNonPositive
#[test]
fn test_ctor_rejects_non_positive() {
    assert_eq!(
        "maxBytes must be > 0: 0",
        panic_msg(|| CacheMemoryBudget::new(0))
    );
    assert_eq!(
        "maxBytes must be > 0: -1",
        panic_msg(|| CacheMemoryBudget::new(-1))
    );
}

// Java: CacheMemoryBudgetTest#testAllOrNothing
#[test]
fn test_all_or_nothing() {
    let budget = CacheMemoryBudget::new(100);
    assert_eq!(60, budget.try_reserve(60));
    // only 40 left; a 60-byte request must reserve nothing, not 40
    assert_eq!(0, budget.try_reserve(60));
    assert_eq!(60, budget.reserved_bytes());
    assert_eq!(40, budget.try_reserve(40));
    assert_eq!(0, budget.try_reserve(1));
}

// Java: CacheMemoryBudgetTest#testZeroAndNegativeRequests
#[test]
fn test_zero_and_negative_requests() {
    let budget = CacheMemoryBudget::new(100);
    assert_eq!(0, budget.try_reserve(0));
    assert_eq!(0, budget.try_reserve(-5));
    assert_eq!(0, budget.reserved_bytes());
}

// Java: CacheMemoryBudgetTest#testReleaseRestoresCapacity
#[test]
fn test_release_restores_capacity() {
    let budget = CacheMemoryBudget::new(100);
    assert_eq!(100, budget.try_reserve(100));
    assert_eq!(0, budget.try_reserve(1));
    budget.release(30);
    assert_eq!(30, budget.try_reserve(30));
    budget.release(100);
    assert_eq!(0, budget.reserved_bytes());
    assert_eq!(100, budget.try_reserve(100));
}

// Java: CacheMemoryBudgetTest#testConcurrency
#[test]
fn test_concurrency() {
    let budget = Arc::new(CacheMemoryBudget::new(1000));
    let net_reserved = Arc::new(AtomicI64::new(0));
    let handles: Vec<_> = (0..8u64)
        .map(|t| {
            let budget = budget.clone();
            let net = net_reserved.clone();
            std::thread::spawn(move || {
                let mut seed = 42 + t;
                for _ in 0..5000 {
                    // LCG stand-in for java.util.Random
                    seed = seed
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    let n = 1 + ((seed >> 33) % 100) as i64;
                    let got = budget.try_reserve(n);
                    if got > 0 {
                        net.fetch_add(got, Ordering::SeqCst);
                        let reserved = budget.reserved_bytes();
                        assert!(reserved <= 1000, "over-reserved: {reserved}");
                        budget.release(got);
                        net.fetch_add(-got, Ordering::SeqCst);
                    }
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(0, net_reserved.load(Ordering::SeqCst));
    assert_eq!(0, budget.reserved_bytes());
}
