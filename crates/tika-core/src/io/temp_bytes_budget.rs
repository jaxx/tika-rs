// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io.TempBytesBudget`.

use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

/// A task's shared allowance of temp-file bytes. Once a reservation is
/// refused the limit stays reached: every later reservation fails too.
/// Share it as `Arc<TempBytesBudget>`.
#[derive(Debug)]
pub struct TempBytesBudget {
    max_bytes: i64,
    reserved: AtomicI64,
    limit_reached: AtomicBool,
}

impl TempBytesBudget {
    /// Panics (Java `IllegalArgumentException`) unless `max_bytes > 0`.
    pub fn new(max_bytes: i64) -> Self {
        if max_bytes <= 0 {
            panic!("maxBytes must be > 0: {max_bytes}");
        }
        TempBytesBudget {
            max_bytes,
            reserved: AtomicI64::new(0),
            limit_reached: AtomicBool::new(false),
        }
    }

    pub(crate) fn try_reserve(&self, n: i64) -> bool {
        if self.limit_reached.load(Ordering::SeqCst) {
            return false;
        }
        if n <= 0 {
            return true;
        }
        let mut cur = self.reserved.load(Ordering::SeqCst);
        loop {
            if n > self.max_bytes - cur {
                self.limit_reached.store(true, Ordering::SeqCst);
                return false;
            }
            match self
                .reserved
                .compare_exchange(cur, cur + n, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => return true,
                Err(actual) => cur = actual,
            }
        }
    }

    pub(crate) fn release(&self, n: i64) {
        if n > 0 {
            self.reserved.fetch_sub(n, Ordering::SeqCst);
        }
    }

    pub fn is_limit_reached(&self) -> bool {
        self.limit_reached.load(Ordering::SeqCst)
    }

    pub fn max_bytes(&self) -> i64 {
        self.max_bytes
    }

    pub fn reserved_bytes(&self) -> i64 {
        self.reserved.load(Ordering::SeqCst)
    }
}
