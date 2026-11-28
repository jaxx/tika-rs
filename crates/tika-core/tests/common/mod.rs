// SPDX-License-Identifier: Apache-2.0

//! Shared test helpers (Java test idioms).

#![allow(dead_code)]

pub mod mock;
pub mod probe;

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

// ---- io test helpers ----

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

use tika_core::error::TikaError;
use tika_core::java::io::{ByteArrayInputStream, InputStream, create_temp_directory};

/// JUnit `@TempDir`: a fresh directory, removed with its contents on drop.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        TempDir(create_temp_directory("tika-rs-test-").unwrap())
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
    pub fn file_count(&self) -> usize {
        std::fs::read_dir(&self.0).unwrap().count()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Test content: byte `i` is `i * mul + add` (as Java's `(byte)` cast).
pub fn pattern(size: usize, mul: usize, add: usize) -> Vec<u8> {
    (0..size)
        .map(|i| (i.wrapping_mul(mul).wrapping_add(add)) as u8)
        .collect()
}

/// Java `IOUtils.toByteArray(stream)`.
pub fn read_all(r: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut v = Vec::new();
    r.read_to_end(&mut v)?;
    Ok(v)
}

/// The error carries Java's `TempLimitReachedException`.
pub fn is_temp_limit(e: &io::Error) -> bool {
    matches!(
        TikaError::carried_by(e),
        Some(TikaError::TempLimitReached { .. })
    )
}

/// Java tests' `ByteArrayInputStream` subclasses: counts `close()` calls
/// and can fail reads past `fail_at` (> 0) or fail its close.
pub struct Probe {
    inner: ByteArrayInputStream,
    fail_at: u64,
    read: u64,
    pub closes: Arc<AtomicUsize>,
    close_error: Option<&'static str>,
}

impl Probe {
    pub fn new(data: Vec<u8>, fail_at: u64) -> Self {
        Probe {
            inner: ByteArrayInputStream::new(data),
            fail_at,
            read: 0,
            closes: Arc::new(AtomicUsize::new(0)),
            close_error: None,
        }
    }
    pub fn counting(data: Vec<u8>, closes: Arc<AtomicUsize>) -> Self {
        let mut p = Probe::new(data, 0);
        p.closes = closes;
        p
    }
    pub fn failing_close(data: Vec<u8>, msg: &'static str) -> Self {
        let mut p = Probe::new(data, 0);
        p.close_error = Some(msg);
        p
    }
    fn check(&self) -> io::Result<()> {
        if self.fail_at > 0 && self.read >= self.fail_at {
            return Err(io::Error::other(format!("probe failure at {}", self.read)));
        }
        Ok(())
    }
}

impl Read for Probe {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.check()?;
        let len = if self.fail_at > 0 {
            buf.len().min((self.fail_at - self.read) as usize)
        } else {
            buf.len()
        };
        let n = self.inner.read(&mut buf[..len])?;
        self.read += n as u64;
        Ok(n)
    }
}

impl InputStream for Probe {
    fn available(&mut self) -> io::Result<usize> {
        self.inner.available()
    }
    fn close(&mut self) -> io::Result<()> {
        self.closes
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        match self.close_error {
            Some(m) => Err(io::Error::other(m)),
            None => Ok(()),
        }
    }
}

/// Java's `readFully(SeekableByteChannel)`: from position 0, `size()` bytes.
pub fn read_channel(ch: &mut tika_core::io::SeekableByteChannel) -> Vec<u8> {
    ch.set_position(0).unwrap();
    let mut buf = vec![0u8; ch.size().unwrap() as usize];
    let mut n = 0;
    while n < buf.len() {
        let r = ch.read(&mut buf[n..]).unwrap();
        if r == 0 {
            break;
        }
        n += r;
    }
    buf
}

/// `java.util.Random` (the 48-bit LCG), for tests that seed it.
pub struct JavaRandom(u64);

impl JavaRandom {
    const MULTIPLIER: u64 = 0x5DEECE66D;
    const MASK: u64 = (1 << 48) - 1;

    pub fn new(seed: i64) -> Self {
        JavaRandom((seed as u64 ^ Self::MULTIPLIER) & Self::MASK)
    }

    fn next(&mut self, bits: u32) -> i32 {
        self.0 = (self.0.wrapping_mul(Self::MULTIPLIER).wrapping_add(0xB)) & Self::MASK;
        (self.0 >> (48 - bits)) as i32
    }

    pub fn next_int(&mut self) -> i32 {
        self.next(32)
    }

    /// `nextInt(bound)`.
    pub fn next_int_bound(&mut self, bound: i32) -> i32 {
        assert!(bound > 0);
        if bound & -bound == bound {
            return ((i64::from(bound) * i64::from(self.next(31))) >> 31) as i32;
        }
        loop {
            let bits = self.next(31);
            let val = bits % bound;
            if bits.wrapping_sub(val).wrapping_add(bound - 1) >= 0 {
                return val;
            }
        }
    }

    /// `nextBytes`: four bytes per `nextInt`, low byte first.
    pub fn next_bytes(&mut self, bytes: &mut [u8]) {
        for chunk in bytes.chunks_mut(4) {
            let mut rnd = self.next_int();
            for b in chunk {
                *b = rnd as u8;
                rnd >>= 8;
            }
        }
    }
}
