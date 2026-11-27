// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io.BoundedInputStream`.

use std::io::{self, Read};

use crate::java::io::{InputStream, io_utils_skip};

/// Reads at most `max` bytes from the wrapped stream (`max < 0`: unbounded).
/// Mark/reset delegate to the wrapped stream and restore the position.
/// `close` does not close the wrapped stream (Java does not override it).
#[derive(Debug)]
pub struct BoundedInputStream<S> {
    max: i64,
    inner: S,
    pos: i64,
    mark_pos: i64,
}

impl<S: InputStream> BoundedInputStream<S> {
    pub fn new(max: i64, inner: S) -> Self {
        BoundedInputStream {
            max,
            inner,
            pos: 0,
            mark_pos: 0,
        }
    }

    fn at_bound(&self) -> bool {
        self.max >= 0 && self.pos >= self.max
    }

    /// `pos >= max` (as in Java, always true for an unbounded stream).
    pub fn has_hit_bound(&self) -> bool {
        self.pos >= self.max
    }

    /// Bytes consumed so far (Java `getPos`).
    pub fn pos(&self) -> i64 {
        self.pos
    }

    pub fn into_inner(self) -> S {
        self.inner
    }
}

impl<S: InputStream> Read for BoundedInputStream<S> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.at_bound() {
            return Ok(0);
        }
        let max_read = if self.max >= 0 {
            (buf.len() as i64).min(self.max - self.pos) as usize
        } else {
            buf.len()
        };
        let n = self.inner.read(&mut buf[..max_read])?;
        self.pos += n as i64;
        Ok(n)
    }
}

impl<S: InputStream> InputStream for BoundedInputStream<S> {
    fn read_byte(&mut self) -> io::Result<Option<u8>> {
        if self.at_bound() {
            return Ok(None);
        }
        let result = self.inner.read_byte()?;
        // Java quirk: the position advances even when the read hit EOF.
        self.pos += 1;
        Ok(result)
    }

    fn skip(&mut self, n: i64) -> io::Result<i64> {
        let to_skip = if self.max >= 0 {
            n.min(self.max - self.pos)
        } else {
            n
        };
        if to_skip <= 0 {
            return Ok(0);
        }
        let skipped = io_utils_skip(&mut self.inner, to_skip)?;
        self.pos += skipped;
        Ok(skipped)
    }

    fn reset(&mut self) -> io::Result<()> {
        self.inner.reset()?;
        self.pos = self.mark_pos;
        Ok(())
    }

    fn mark(&mut self, read_limit: usize) {
        self.inner.mark(read_limit);
        self.mark_pos = self.pos;
    }

    fn available(&mut self) -> io::Result<usize> {
        self.inner.available()
    }

    fn mark_supported(&self) -> bool {
        self.inner.mark_supported()
    }
}
