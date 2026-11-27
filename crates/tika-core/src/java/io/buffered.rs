// SPDX-License-Identifier: Apache-2.0

//! Ports of `java.io.BufferedInputStream` (JDK 21) and
//! `java.io.BufferedOutputStream`. Tika's sources rely on their exact mark
//! rules: a mark survives a reset while the buffer can hold it (it grows up
//! to the read limit) and is dropped once reading passes the limit, which
//! is when a source falls back to re-opening.

use std::io::{self, Read, Write};

use super::{InputStream, read_retrying};

const DEFAULT_BUFFER_SIZE: usize = 8192;
/// `jdk.internal.util.ArraysSupport.SOFT_MAX_ARRAY_LENGTH`.
const SOFT_MAX_ARRAY_LENGTH: usize = i32::MAX as usize - 8;

fn stream_closed() -> io::Error {
    io::Error::other("Stream closed")
}

/// Java `java.io.BufferedInputStream`. After [`close`](InputStream::close)
/// every call fails with `IOException("Stream closed")`; closing twice is a
/// no-op, so the wrapped stream is closed exactly once.
#[derive(Debug)]
pub struct BufferedInputStream<S> {
    inner: Option<S>,
    buf: Vec<u8>,
    count: usize,
    pos: usize,
    /// `-1` in Java = no mark.
    markpos: Option<usize>,
    marklimit: usize,
}

impl<S: InputStream> BufferedInputStream<S> {
    pub fn new(inner: S) -> Self {
        Self::with_capacity(inner, DEFAULT_BUFFER_SIZE)
    }

    pub fn with_capacity(inner: S, size: usize) -> Self {
        assert!(size > 0, "Buffer size <= 0");
        BufferedInputStream {
            inner: Some(inner),
            buf: vec![0; size],
            count: 0,
            pos: 0,
            markpos: None,
            marklimit: 0,
        }
    }

    pub fn is_closed(&self) -> bool {
        self.inner.is_none()
    }

    pub fn get_ref(&self) -> Option<&S> {
        self.inner.as_ref()
    }

    fn input(&mut self) -> io::Result<&mut S> {
        self.inner.as_mut().ok_or_else(stream_closed)
    }

    fn fill(&mut self) -> io::Result<()> {
        match self.markpos {
            None => self.pos = 0, // no mark: throw away the buffer
            Some(markpos) if self.pos >= self.buf.len() => {
                if markpos > 0 {
                    // can throw away the early part of the buffer
                    let sz = self.pos - markpos;
                    self.buf.copy_within(markpos..self.pos, 0);
                    self.pos = sz;
                    self.markpos = Some(0);
                } else if self.buf.len() >= self.marklimit {
                    self.markpos = None; // buffer got too big, invalidate mark
                    self.pos = 0; // drop buffer contents
                } else {
                    // grow: ArraysSupport.newLength(pos, 1, pos), capped
                    let nsz = (self.pos + self.pos.max(1))
                        .min(SOFT_MAX_ARRAY_LENGTH)
                        .min(self.marklimit);
                    self.buf.resize(nsz, 0);
                }
            }
            Some(_) => {}
        }
        self.count = self.pos;
        let pos = self.pos;
        let inner = self.inner.as_mut().ok_or_else(stream_closed)?;
        let n = read_retrying(inner, &mut self.buf[pos..])?;
        if n > 0 {
            self.count = n + pos;
        }
        Ok(())
    }

    /// `read1`: `None` = Java `-1`.
    fn read1(&mut self, b: &mut [u8]) -> io::Result<Option<usize>> {
        let mut avail = self.count - self.pos;
        if avail == 0 {
            // A large read with no mark skips the buffer ("cascade harmlessly").
            let size = self.buf.len().max(self.marklimit);
            if b.len() >= size && self.markpos.is_none() {
                let n = read_retrying(self.input()?, b)?;
                return Ok(if n == 0 { None } else { Some(n) });
            }
            self.fill()?;
            avail = self.count - self.pos;
            if avail == 0 {
                return Ok(None);
            }
        }
        let cnt = avail.min(b.len());
        b[..cnt].copy_from_slice(&self.buf[self.pos..self.pos + cnt]);
        self.pos += cnt;
        Ok(Some(cnt))
    }
}

impl<S: InputStream> Read for BufferedInputStream<S> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.input()?;
        if b.is_empty() {
            return Ok(0);
        }
        let mut n = 0;
        loop {
            match self.read1(&mut b[n..])? {
                None => return Ok(n),
                Some(nread) => n += nread,
            }
            if n >= b.len() {
                return Ok(n);
            }
            // not closed but no bytes available: return what we have
            if self.input()?.available()? == 0 {
                return Ok(n);
            }
        }
    }
}

impl<S: InputStream> InputStream for BufferedInputStream<S> {
    fn read_byte(&mut self) -> io::Result<Option<u8>> {
        self.input()?;
        if self.pos >= self.count {
            self.fill()?;
            if self.pos >= self.count {
                return Ok(None);
            }
        }
        self.pos += 1;
        Ok(Some(self.buf[self.pos - 1]))
    }

    fn skip(&mut self, n: i64) -> io::Result<i64> {
        self.input()?;
        if n <= 0 {
            return Ok(0);
        }
        let mut avail = (self.count - self.pos) as i64;
        if avail <= 0 {
            // no mark: nothing to keep in the buffer
            if self.markpos.is_none() {
                return self.input()?.skip(n);
            }
            // fill the buffer to save bytes for reset
            self.fill()?;
            avail = (self.count - self.pos) as i64;
            if avail <= 0 {
                return Ok(0);
            }
        }
        let skipped = avail.min(n);
        self.pos += skipped as usize;
        Ok(skipped)
    }

    fn available(&mut self) -> io::Result<usize> {
        let n = self.count - self.pos;
        let avail = self.input()?.available()?;
        Ok(n.saturating_add(avail).min(i32::MAX as usize))
    }

    fn mark_supported(&self) -> bool {
        true
    }

    fn mark(&mut self, read_limit: usize) {
        self.marklimit = read_limit;
        self.markpos = Some(self.pos);
    }

    fn reset(&mut self) -> io::Result<()> {
        self.input()?;
        match self.markpos {
            None => Err(io::Error::other("Resetting to invalid mark")),
            Some(m) => {
                self.pos = m;
                Ok(())
            }
        }
    }

    fn close(&mut self) -> io::Result<()> {
        self.buf = Vec::new();
        match self.inner.take() {
            Some(mut input) => input.close(),
            None => Ok(()),
        }
    }
}

/// Java `java.io.BufferedOutputStream` (8 KiB buffer). Unlike
/// [`std::io::BufWriter`] it never flushes on drop: Tika's caches close the
/// raw stream underneath and deliberately drop the unflushed tail
/// ([`discard_into_inner`](Self::discard_into_inner)).
#[derive(Debug)]
pub struct BufferedOutputStream<W> {
    out: W,
    buf: Vec<u8>,
    count: usize,
}

impl<W: Write> BufferedOutputStream<W> {
    pub fn new(out: W) -> Self {
        BufferedOutputStream {
            out,
            buf: vec![0; DEFAULT_BUFFER_SIZE],
            count: 0,
        }
    }

    fn flush_buffer(&mut self) -> io::Result<()> {
        if self.count > 0 {
            let n = self.count;
            self.count = 0;
            self.out.write_all(&self.buf[..n])?;
        }
        Ok(())
    }

    /// The wrapped stream; buffered bytes are dropped unwritten.
    pub fn discard_into_inner(self) -> W {
        self.out
    }
}

impl<W: Write> Write for BufferedOutputStream<W> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.write_all(b)?;
        Ok(b.len())
    }

    /// Java `write(b, off, len)`: a chunk at least as big as the buffer is
    /// written straight through after a flush.
    fn write_all(&mut self, b: &[u8]) -> io::Result<()> {
        if b.len() >= self.buf.len() {
            self.flush_buffer()?;
            return self.out.write_all(b);
        }
        if b.len() > self.buf.len() - self.count {
            self.flush_buffer()?;
        }
        self.buf[self.count..self.count + b.len()].copy_from_slice(b);
        self.count += b.len();
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flush_buffer()?;
        self.out.flush()
    }
}
