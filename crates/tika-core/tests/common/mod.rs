// SPDX-License-Identifier: Apache-2.0

//! Shared test helpers (Java test idioms).

#![allow(dead_code)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};

/// Java `assertThrows` for unchecked exceptions, which tika-rs ports as
/// panics: runs `f`, asserts it panics, returns the panic message.
pub fn panic_msg<R>(f: impl FnOnce() -> R) -> String {
    let err = match catch_unwind(AssertUnwindSafe(f)) {
        Ok(_) => panic!("expected a panic"),
        Err(e) => e,
    };
    if let Some(s) = err.downcast_ref::<String>() {
        s.clone()
    } else if let Some(s) = err.downcast_ref::<&str>() {
        (*s).to_string()
    } else {
        String::new()
    }
}

/// Stand-in for Java's `System.nanoTime()` uniqueness suffix: registries are
/// process-global, so every test name must be unique.
pub fn unique() -> u64 {
    static N: AtomicU64 = AtomicU64::new(0);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos() as u64;
    t.wrapping_add(N.fetch_add(1, Ordering::Relaxed))
}
