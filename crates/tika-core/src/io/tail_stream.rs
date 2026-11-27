// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io.TailStream`.

use std::io::{self, Read};

use crate::java::io::InputStream;

const SKIP_SIZE: i64 = 4096;

/// Passes reads through and keeps the last `size` bytes read
/// ([`tail`](Self::tail)). `mark`/`reset` save and restore the tail state
/// only; the wrapped stream is not rewound (as in Java).
#[derive(Debug)]
pub struct TailStream<S> {
    inner: S,
    tail_buffer: Vec<u8>,
    tail_size: usize,
    mark_buffer: Option<Vec<u8>>,
    bytes_read: i64,
    mark_bytes_read: i64,
    current_index: usize,
    mark_index: usize,
}

impl<S: InputStream> TailStream<S> {
    pub fn new(inner: S, size: usize) -> Self {
        TailStream {
            inner,
            tail_buffer: vec![0; size],
            tail_size: size,
            mark_buffer: None,
            bytes_read: 0,
            mark_bytes_read: 0,
            current_index: 0,
            mark_index: 0,
        }
    }

    /// The last `min(size, bytes read)` bytes, oldest first (Java `getTail`).
    pub fn tail(&self) -> Vec<u8> {
        let size = (self.tail_size as i64).min(self.bytes_read) as usize;
        let mut result = vec![0; size];
        // Java copies `size - currentIndex` bytes from currentIndex, then
        // `currentIndex` from 0 (the ring buffer unrolled).
        let first = size - self.current_index;
        result[..first]
            .copy_from_slice(&self.tail_buffer[self.current_index..self.current_index + first]);
        result[first..].copy_from_slice(&self.tail_buffer[..self.current_index]);
        result
    }

    pub fn into_inner(self) -> S {
        self.inner
    }

    fn append_byte(&mut self, b: u8) {
        self.tail_buffer[self.current_index] = b;
        self.current_index += 1;
        if self.current_index >= self.tail_size {
            self.current_index = 0;
        }
        self.bytes_read += 1;
    }

    fn append_buf(&mut self, buf: &[u8]) {
        let length = buf.len();
        if length >= self.tail_size {
            // replace the tail buffer
            self.tail_buffer
                .copy_from_slice(&buf[length - self.tail_size..]);
            self.current_index = 0;
        } else {
            let remaining = self.tail_size - self.current_index;
            let size1 = remaining.min(length);
            self.tail_buffer[self.current_index..self.current_index + size1]
                .copy_from_slice(&buf[..size1]);
            self.tail_buffer[..length - size1].copy_from_slice(&buf[size1..]);
            self.current_index = (self.current_index + length) % self.tail_size;
        }
        self.bytes_read += length as i64;
    }
}

/// Java `read(buf, ofs, length)`. Java's `read(byte[])` goes through
/// `FilterInputStream.read(byte[])`, which dispatches to this override and
/// then appends the chunk a second time; Rust has one read path, so a chunk
/// is appended once.
impl<S: InputStream> Read for TailStream<S> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            self.append_buf(&buf[..n]);
        }
        Ok(n)
    }
}

impl<S: InputStream> InputStream for TailStream<S> {
    fn read_byte(&mut self) -> io::Result<Option<u8>> {
        let c = self.inner.read_byte()?;
        if let Some(b) = c {
            self.append_byte(b);
        }
        Ok(c)
    }

    /// Skips by reading (so the tail stays current). Returns `-1` when the
    /// stream was already at its end.
    fn skip(&mut self, n: i64) -> io::Result<i64> {
        let buf_size = n.clamp(0, SKIP_SIZE) as usize;
        let mut buf = vec![0u8; buf_size];
        let mut bytes_skipped: i64 = 0;
        let mut at_eof = false;
        while bytes_skipped < n && !at_eof {
            let len = (buf_size as i64).min(n - bytes_skipped) as usize;
            let read = self.read(&mut buf[..len])?;
            if read == 0 {
                at_eof = true;
            } else {
                bytes_skipped += read as i64;
            }
        }
        Ok(if at_eof && bytes_skipped == 0 {
            -1
        } else {
            bytes_skipped
        })
    }

    fn mark(&mut self, _limit: usize) {
        self.mark_buffer = Some(self.tail_buffer.clone());
        self.mark_index = self.current_index;
        self.mark_bytes_read = self.bytes_read;
    }

    fn reset(&mut self) -> io::Result<()> {
        if let Some(m) = &self.mark_buffer {
            self.tail_buffer.copy_from_slice(m);
            self.current_index = self.mark_index;
            self.bytes_read = self.mark_bytes_read;
        }
        Ok(())
    }

    fn mark_supported(&self) -> bool {
        self.inner.mark_supported()
    }

    fn available(&mut self) -> io::Result<usize> {
        self.inner.available()
    }

    fn close(&mut self) -> io::Result<()> {
        self.inner.close()
    }
}
