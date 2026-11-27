// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io.LookaheadInputStream`.

use std::io::{self, Read};

use crate::java::io::InputStream;

/// Reads ahead at most `n` bytes of a stream, then rewinds it: the
/// constructor marks the stream and [`close`](InputStream::close) (also run
/// on drop, Java's try-with-resources) resets it. Has its own mark/reset
/// over the buffered bytes. A `None` stream reads as empty.
#[derive(Debug)]
pub struct LookaheadInputStream<'a, S: InputStream + ?Sized> {
    stream: Option<&'a mut S>,
    buffer: Vec<u8>,
    buffered: usize,
    position: usize,
    mark: usize,
}

impl<'a, S: InputStream + ?Sized> LookaheadInputStream<'a, S> {
    pub fn new(stream: Option<&'a mut S>, n: usize) -> Self {
        let mut stream = stream;
        if let Some(s) = stream.as_deref_mut() {
            s.mark(n);
        }
        LookaheadInputStream {
            stream,
            buffer: vec![0; n],
            buffered: 0,
            position: 0,
            mark: 0,
        }
    }

    fn remaining(&self) -> usize {
        self.buffered - self.position
    }

    fn fill(&mut self) -> io::Result<()> {
        if self.remaining() == 0 && self.buffered < self.buffer.len() {
            if let Some(s) = self.stream.as_deref_mut() {
                // buffered < len, so 0 means end of stream (Java -1)
                let n = s.read(&mut self.buffer[self.buffered..])?;
                if n > 0 {
                    self.buffered += n;
                } else {
                    self.close()?;
                }
            }
        }
        Ok(())
    }
}

impl<S: InputStream + ?Sized> Read for LookaheadInputStream<'_, S> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.fill()?;
        let len = b.len().min(self.remaining());
        b[..len].copy_from_slice(&self.buffer[self.position..self.position + len]);
        self.position += len;
        Ok(len)
    }
}

impl<S: InputStream + ?Sized> InputStream for LookaheadInputStream<'_, S> {
    fn read_byte(&mut self) -> io::Result<Option<u8>> {
        self.fill()?;
        if self.buffered > self.position {
            self.position += 1;
            Ok(Some(self.buffer[self.position - 1]))
        } else {
            Ok(None)
        }
    }

    /// Java does not guard `n < 0` (it would move the position backwards and
    /// fail on the next read); here a negative count skips nothing.
    fn skip(&mut self, n: i64) -> io::Result<i64> {
        self.fill()?;
        let n = n.clamp(0, self.remaining() as i64);
        self.position += n as usize;
        Ok(n)
    }

    fn available(&mut self) -> io::Result<usize> {
        Ok(self.remaining())
    }

    fn mark_supported(&self) -> bool {
        true
    }

    fn mark(&mut self, _read_limit: usize) {
        self.mark = self.position;
    }

    fn reset(&mut self) -> io::Result<()> {
        self.position = self.mark;
        Ok(())
    }

    /// Rewinds the wrapped stream (once).
    fn close(&mut self) -> io::Result<()> {
        if let Some(s) = self.stream.take() {
            s.reset()?;
        }
        Ok(())
    }
}

impl<S: InputStream + ?Sized> Drop for LookaheadInputStream<'_, S> {
    fn drop(&mut self) {
        if let Err(e) = InputStream::close(self) {
            log::warn!("LookaheadInputStream: reset of the wrapped stream failed: {e}");
        }
    }
}
