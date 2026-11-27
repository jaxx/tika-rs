// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io.CacheMemoryBudget`.

use std::sync::atomic::{AtomicI64, Ordering};

/// A shared pool of heap bytes that stream caches may hold past their
/// per-object in-memory threshold. Reservations are all-or-nothing. Share
/// it as `Arc<CacheMemoryBudget>`.
#[derive(Debug)]
pub struct CacheMemoryBudget {
    max_bytes: i64,
    reserved: AtomicI64,
}

impl CacheMemoryBudget {
    /// Panics (Java `IllegalArgumentException`) unless `max_bytes > 0`.
    pub fn new(max_bytes: i64) -> Self {
        if max_bytes <= 0 {
            panic!("maxBytes must be > 0: {max_bytes}");
        }
        CacheMemoryBudget {
            max_bytes,
            reserved: AtomicI64::new(0),
        }
    }

    /// Reserve exactly `n` bytes, or nothing: returns `n` or `0`.
    pub fn try_reserve(&self, n: i64) -> i64 {
        if n <= 0 {
            return 0;
        }
        let mut cur = self.reserved.load(Ordering::SeqCst);
        loop {
            if cur + n > self.max_bytes {
                return 0;
            }
            match self
                .reserved
                .compare_exchange(cur, cur + n, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => return n,
                Err(actual) => cur = actual,
            }
        }
    }

    pub fn release(&self, n: i64) {
        if n > 0 {
            self.reserved.fetch_sub(n, Ordering::SeqCst);
        }
    }

    pub fn max_bytes(&self) -> i64 {
        self.max_bytes
    }

    pub fn reserved_bytes(&self) -> i64 {
        self.reserved.load(Ordering::SeqCst)
    }
}
