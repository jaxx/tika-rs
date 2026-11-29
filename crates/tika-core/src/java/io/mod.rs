// SPDX-License-Identifier: Apache-2.0

//! Java's `InputStream` contract (`java.io.InputStream`) on top of
//! [`std::io::Read`], the JDK streams Tika builds on (`ByteArrayInputStream`,
//! `BufferedInputStream`, `BufferedOutputStream`, file streams) and the
//! commons-io helpers (`IOUtils.skip`, `skipFully`).
//!
//! Mapping: Java `read(b, off, len)` is [`Read::read`] on `&mut b[off..off +
//! len]`, and its `-1` (end of stream) is `Ok(0)` for a non-empty buffer;
//! Java `read()` is [`InputStream::read_byte`] (`None` = `-1`). `skip`,
//! `available`, `mark`, `reset`, `markSupported` and `close` are trait
//! methods with Java's defaults, so ported streams override exactly what
//! their Java class overrides.

use std::io::{self, ErrorKind, Read};
use std::sync::Arc;

mod buffered;
mod file;
mod reader;
mod writer;

pub use buffered::{BufferedInputStream, BufferedOutputStream};
pub use file::{FileInputStream, create_temp_directory, create_temp_file};
pub use reader::{InputStreamReader, Reader};
pub use writer::{OutputStreamWriter, StringWriter, Writer};

/// An owned, sendable Java `InputStream`.
pub type BoxInputStream = Box<dyn InputStream + Send>;

/// commons-io `IOUtils` skip buffer size (`DEFAULT_BUFFER_SIZE`).
const SKIP_BUFFER_SIZE: usize = 8192;
/// `java.io.InputStream.MAX_SKIP_BUFFER_SIZE`.
const MAX_SKIP_BUFFER_SIZE: usize = 2048;

/// Read into `buf`, retrying on `Interrupted` (Java never reports it).
pub(crate) fn read_retrying<R: Read + ?Sized>(r: &mut R, buf: &mut [u8]) -> io::Result<usize> {
    loop {
        match r.read(buf) {
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            other => return other,
        }
    }
}

/// Java `java.io.InputStream`. See the module docs for the mapping.
pub trait InputStream: Read {
    /// Java `read()`: the next byte, `None` at end of stream.
    fn read_byte(&mut self) -> io::Result<Option<u8>> {
        let mut b = [0u8; 1];
        Ok(match read_retrying(self, &mut b)? {
            0 => None,
            _ => Some(b[0]),
        })
    }

    /// Java `skip(n)`: default reads and discards; `n <= 0` skips nothing.
    fn skip(&mut self, n: i64) -> io::Result<i64> {
        if n <= 0 {
            return Ok(0);
        }
        let mut remaining = n;
        let mut buf = vec![0u8; MAX_SKIP_BUFFER_SIZE.min(n as usize)];
        while remaining > 0 {
            let want = buf.len().min(remaining as usize);
            let r = read_retrying(self, &mut buf[..want])?;
            if r == 0 {
                break;
            }
            remaining -= r as i64;
        }
        Ok(n - remaining)
    }

    /// Java `available()`: bytes readable without blocking (default 0).
    fn available(&mut self) -> io::Result<usize> {
        Ok(0)
    }

    /// Java `markSupported()` (default `false`).
    fn mark_supported(&self) -> bool {
        false
    }

    /// Java `mark(readlimit)` (default no-op).
    fn mark(&mut self, _read_limit: usize) {}

    /// Java `reset()` (default: `IOException("mark/reset not supported")`).
    fn reset(&mut self) -> io::Result<()> {
        Err(io::Error::other("mark/reset not supported"))
    }

    /// Java `close()` (default no-op).
    fn close(&mut self) -> io::Result<()> {
        Ok(())
    }

    /// Java `readNBytes(len)`: up to `len` bytes, fewer only at end of stream.
    fn read_n_bytes(&mut self, len: usize) -> io::Result<Vec<u8>> {
        let mut out = vec![0u8; len];
        let n = self.read_n_bytes_into(&mut out)?;
        out.truncate(n);
        Ok(out)
    }

    /// Java `readNBytes(b, off, len)`: fill `buf` unless the stream ends
    /// first; returns the count.
    fn read_n_bytes_into(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut n = 0;
        while n < buf.len() {
            let r = read_retrying(self, &mut buf[n..])?;
            if r == 0 {
                break;
            }
            n += r;
        }
        Ok(n)
    }
}

impl<S: InputStream + ?Sized> InputStream for &mut S {
    fn read_byte(&mut self) -> io::Result<Option<u8>> {
        (**self).read_byte()
    }
    fn skip(&mut self, n: i64) -> io::Result<i64> {
        (**self).skip(n)
    }
    fn available(&mut self) -> io::Result<usize> {
        (**self).available()
    }
    fn mark_supported(&self) -> bool {
        (**self).mark_supported()
    }
    fn mark(&mut self, read_limit: usize) {
        (**self).mark(read_limit)
    }
    fn reset(&mut self) -> io::Result<()> {
        (**self).reset()
    }
    fn close(&mut self) -> io::Result<()> {
        (**self).close()
    }
}

impl<S: InputStream + ?Sized> InputStream for Box<S> {
    fn read_byte(&mut self) -> io::Result<Option<u8>> {
        (**self).read_byte()
    }
    fn skip(&mut self, n: i64) -> io::Result<i64> {
        (**self).skip(n)
    }
    fn available(&mut self) -> io::Result<usize> {
        (**self).available()
    }
    fn mark_supported(&self) -> bool {
        (**self).mark_supported()
    }
    fn mark(&mut self, read_limit: usize) {
        (**self).mark(read_limit)
    }
    fn reset(&mut self) -> io::Result<()> {
        (**self).reset()
    }
    fn close(&mut self) -> io::Result<()> {
        (**self).close()
    }
}

/// Any [`Read`] as a Java `InputStream` with the default (no mark/reset)
/// behaviour.
#[derive(Debug)]
pub struct ReadInputStream<R>(pub R);

impl<R: Read> Read for ReadInputStream<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}
impl<R: Read> InputStream for ReadInputStream<R> {}

/// Java `java.io.ByteArrayInputStream` over a shared buffer: reads
/// `buf[offset..offset + length]`; the mark starts at `offset` and the read
/// limit is ignored. Sharing (`Arc`) stands in for Java passing the same
/// array to several readers.
#[derive(Debug, Clone)]
pub struct ByteArrayInputStream {
    buf: Arc<Vec<u8>>,
    pos: usize,
    count: usize,
    mark: usize,
}

impl ByteArrayInputStream {
    pub fn new(buf: impl Into<Vec<u8>>) -> Self {
        Self::with_range(Arc::new(buf.into()), 0, usize::MAX)
    }

    /// Java `new ByteArrayInputStream(buf, offset, length)`.
    pub fn with_range(buf: Arc<Vec<u8>>, offset: usize, length: usize) -> Self {
        let count = offset.saturating_add(length).min(buf.len());
        ByteArrayInputStream {
            buf,
            pos: offset,
            count,
            mark: offset,
        }
    }

    pub fn position(&self) -> usize {
        self.pos
    }
}

impl Read for ByteArrayInputStream {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let n = out.len().min(self.count.saturating_sub(self.pos));
        out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

impl InputStream for ByteArrayInputStream {
    fn skip(&mut self, n: i64) -> io::Result<i64> {
        let k = (self.count.saturating_sub(self.pos) as i64).min(n.max(0));
        self.pos += k as usize;
        Ok(k)
    }
    fn available(&mut self) -> io::Result<usize> {
        Ok(self.count.saturating_sub(self.pos))
    }
    fn mark_supported(&self) -> bool {
        true
    }
    fn mark(&mut self, _read_limit: usize) {
        self.mark = self.pos;
    }
    fn reset(&mut self) -> io::Result<()> {
        self.pos = self.mark;
        Ok(())
    }
}

/// commons-io `IOUtils.skip(input, toSkip)`: skips by *reading* (never
/// trusts the stream's own `skip`); returns the bytes actually skipped.
/// Panics on a negative count (Java `IllegalArgumentException`).
pub fn io_utils_skip<S: InputStream + ?Sized>(input: &mut S, to_skip: i64) -> io::Result<i64> {
    if to_skip < 0 {
        panic!("Skip count must be non-negative, actual: {to_skip}");
    }
    let mut buf = [0u8; SKIP_BUFFER_SIZE];
    let mut remain = to_skip;
    while remain > 0 {
        let want = buf.len().min(remain as usize);
        let n = read_retrying(input, &mut buf[..want])?;
        if n == 0 {
            break;
        }
        remain -= n as i64;
    }
    Ok(to_skip - remain)
}

/// commons-io `IOUtils.skipFully`: skip exactly `to_skip` bytes or fail with
/// Java's `EOFException` message (`ErrorKind::UnexpectedEof`).
pub fn io_utils_skip_fully<S: InputStream + ?Sized>(input: &mut S, to_skip: i64) -> io::Result<()> {
    let skipped = io_utils_skip(input, to_skip)?;
    if skipped != to_skip {
        return Err(io::Error::new(
            ErrorKind::UnexpectedEof,
            format!("Bytes to skip: {to_skip} actual: {skipped}"),
        ));
    }
    Ok(())
}

/// Lock a mutex, ignoring poisoning (a panic elsewhere must not turn every
/// later close into a second panic).
pub(crate) fn lock<T: ?Sized>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl std::fmt::Debug for dyn InputStream + Send {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("InputStream")
    }
}

/// `java.io.FilenameFilter`: accepts or rejects a file name in a
/// directory. Lives in the `ParseContext` as `Arc<dyn FilenameFilter>`
/// (`ParsingEmbeddedDocumentExtractor` asks it about embedded names).
pub trait FilenameFilter: Send + Sync {
    /// `accept(dir, name)`.
    fn accept(&self, dir: &std::path::Path, name: &str) -> bool;
}
