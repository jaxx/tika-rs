// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io.StreamCache`.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};

use crate::error::TikaError;
use crate::io::channel::SeekableByteChannel;
use crate::io::temporary_resources::{ChargingOutputStream, Closer};
use crate::io::{CacheMemoryBudget, TemporaryResources};
use crate::java::io::{BufferedOutputStream, InputStream, lock, read_retrying};

/// Per-object in-memory threshold (1 MiB).
pub const DEFAULT_MEMORY_THRESHOLD: usize = 1024 * 1024;
const MAX_ARRAY_SIZE: i64 = i32::MAX as i64 - 8;
const WINDOW_SIZE: usize = 8192;

/// A copy of a stored failure: Java rethrows the same exception object on
/// every later call; Rust errors are not `Clone`, so an equal one.
fn copy_error(e: &io::Error) -> io::Error {
    match TikaError::carried_by(e) {
        Some(TikaError::TempLimitReached { max_bytes }) => {
            TikaError::temp_limit_reached(*max_bytes).into_io_error()
        }
        _ => io::Error::new(e.kind(), e.to_string()),
    }
}

struct State {
    self_weak: Weak<Mutex<State>>,
    memory_threshold: i64,
    tmp: TemporaryResources,
    budget: Option<Arc<CacheMemoryBudget>>,
    reserved: i64,
    channel_pins: i32,
    /// Java `memoryBuffer`: `len()` is the Java array length (capacity).
    memory_buffer: Option<Arc<Vec<u8>>>,
    memory_size: usize,
    suffix: String,
    spill_file: Option<PathBuf>,
    reader: Option<File>,
    window: Vec<u8>,
    window_start: i64,
    window_length: usize,
    /// Java `spillOutputStream` over `spillRaw`.
    spill_out: Option<BufferedOutputStream<ChargingOutputStream>>,
    total_size: i64,
    closed: bool,
    failure: Option<io::Error>,
}

impl Drop for State {
    /// Not in Java: a cache dropped unclosed still returns its reservation.
    fn drop(&mut self) {
        if let Some(b) = &self.budget {
            b.release(self.reserved);
        }
    }
}

impl State {
    fn check_usable(&self) -> io::Result<()> {
        if self.closed {
            return Err(io::Error::other("StreamCache is closed"));
        }
        match &self.failure {
            Some(e) => Err(copy_error(e)),
            None => Ok(()),
        }
    }

    fn fail(&mut self, e: &io::Error) {
        self.failure = Some(copy_error(e));
        self.memory_buffer = None;
        self.memory_size = 0;
        self.maybe_release_reserved();
        if let Some(out) = self.spill_out.take() {
            let _ = out.discard_into_inner().close();
        }
    }

    fn mem_len(&self) -> usize {
        self.memory_buffer.as_ref().map_or(0, |b| b.len())
    }

    fn can_keep_in_memory(&mut self, additional: usize) -> bool {
        let needed = self.memory_size as i64 + additional as i64;
        if needed <= self.memory_threshold {
            return true;
        }
        let Some(budget) = self.budget.clone() else {
            return false;
        };
        if needed > MAX_ARRAY_SIZE {
            return false;
        }
        let len = self.mem_len() as i64;
        if needed <= len {
            return true;
        }
        let target_capacity = MAX_ARRAY_SIZE.min((len * 2).max(needed));
        let delta = target_capacity - self.memory_threshold.max(len);
        if budget.try_reserve(delta) != delta {
            return false;
        }
        self.reserved += delta;
        true
    }

    fn maybe_release_reserved(&mut self) {
        if let Some(b) = &self.budget {
            if self.reserved > 0
                && self.channel_pins == 0
                && (self.closed || self.memory_buffer.is_none())
            {
                b.release(self.reserved);
                self.reserved = 0;
            }
        }
    }

    fn ensure_memory_capacity(&mut self, needed: usize) {
        let len = self.mem_len();
        if needed <= len {
            return;
        }
        let cap = match self.budget {
            None => self.memory_threshold,
            Some(_) => (self.memory_threshold + self.reserved).min(MAX_ARRAY_SIZE),
        };
        let new_size = cap.min((len as i64 * 2).max(needed as i64)) as usize;
        let mut nb = vec![0u8; new_size];
        if let Some(old) = &self.memory_buffer {
            nb[..self.memory_size].copy_from_slice(&old[..self.memory_size]);
        }
        self.memory_buffer = Some(Arc::new(nb));
    }

    fn append_mem(&mut self, b: &[u8]) {
        self.ensure_memory_capacity(self.memory_size + b.len());
        let size = self.memory_size;
        let buf = Arc::make_mut(self.memory_buffer.as_mut().expect("in memory"));
        buf[size..size + b.len()].copy_from_slice(b);
        self.memory_size += b.len();
    }

    fn append(&mut self, b: &[u8]) -> io::Result<()> {
        self.check_usable()?;
        if self.memory_buffer.is_some() && self.can_keep_in_memory(b.len()) {
            self.append_mem(b);
        } else {
            self.spill_to_file()?;
            let r = self.spill_out.as_mut().expect("spilling").write_all(b);
            if let Err(e) = r {
                self.fail(&e);
                return Err(e);
            }
        }
        self.total_size += b.len() as i64;
        Ok(())
    }

    fn spill_to_file(&mut self) -> io::Result<()> {
        self.check_usable()?;
        if self.spill_file.is_some() {
            return Ok(()); // already spilled
        }
        let path = self.tmp.create_temp_file(&self.suffix)?;
        self.spill_file = Some(path.clone());
        let weak = self.self_weak.clone();
        self.tmp.add_resource(move || match weak.upgrade() {
            Some(s) => lock(&s).close(),
            None => Ok(()),
        });
        let raw = self.tmp.new_output_stream(&path)?;
        self.spill_out = Some(BufferedOutputStream::new(raw));
        if self.memory_size > 0 {
            let buf = self.memory_buffer.clone().expect("in memory");
            let size = self.memory_size;
            let r = self
                .spill_out
                .as_mut()
                .expect("spilling")
                .write_all(&buf[..size]);
            if let Err(e) = r {
                self.fail(&e);
                return Err(e);
            }
        }
        self.memory_buffer = None;
        self.memory_size = 0;
        self.maybe_release_reserved();
        Ok(())
    }

    fn flush_spill_stream(&mut self) -> io::Result<()> {
        if let Some(out) = self.spill_out.as_mut() {
            if let Err(e) = out.flush() {
                self.fail(&e);
                return Err(e);
            }
        }
        Ok(())
    }

    fn reader(&mut self) -> io::Result<&mut File> {
        if self.reader.is_none() {
            let path = self.spill_file.as_ref().expect("spilled");
            self.reader = Some(File::open(path)?);
        }
        Ok(self.reader.as_mut().expect("opened"))
    }

    fn read_at(&mut self, position: i64) -> io::Result<Option<u8>> {
        self.check_usable()?;
        if position < 0 || position >= self.total_size {
            return Ok(None);
        }
        if let Some(buf) = &self.memory_buffer {
            return Ok(Some(buf[position as usize]));
        }
        if position < self.window_start || position >= self.window_start + self.window_length as i64
        {
            self.flush_spill_stream()?;
            let raf = self.reader()?;
            raf.seek(SeekFrom::Start(position as u64))?;
            let mut window = std::mem::take(&mut self.window);
            let r = read_retrying(self.reader()?, &mut window);
            self.window = window;
            self.window_length = r?;
            self.window_start = position;
            if self.window_length == 0 {
                return Ok(None);
            }
        }
        Ok(Some(self.window[(position - self.window_start) as usize]))
    }

    fn read_at_into(&mut self, position: i64, b: &mut [u8]) -> io::Result<Option<usize>> {
        self.check_usable()?;
        if position < 0 || position >= self.total_size {
            return Ok(None);
        }
        let available = (b.len() as i64).min(self.total_size - position) as usize;
        if let Some(buf) = &self.memory_buffer {
            let p = position as usize;
            b[..available].copy_from_slice(&buf[p..p + available]);
            return Ok(Some(available));
        }
        if position >= self.window_start
            && position + available as i64 <= self.window_start + self.window_length as i64
        {
            let from = (position - self.window_start) as usize;
            b[..available].copy_from_slice(&self.window[from..from + available]);
            return Ok(Some(available));
        }
        self.flush_spill_stream()?;
        let raf = self.reader()?;
        raf.seek(SeekFrom::Start(position as u64))?;
        let n = read_retrying(raf, &mut b[..available])?;
        Ok(if n == 0 && available > 0 {
            None
        } else {
            Some(n)
        })
    }

    fn trim(&mut self) {
        let Some(buf) = &self.memory_buffer else {
            return;
        };
        if buf.len() - self.memory_size <= WINDOW_SIZE {
            return;
        }
        let new_len = self.memory_size.max(1);
        let mut nb = vec![0u8; new_len];
        let keep = self.memory_size.min(new_len);
        nb[..keep].copy_from_slice(&buf[..keep]);
        self.memory_buffer = Some(Arc::new(nb));
        let target = (new_len as i64 - self.memory_threshold).max(0);
        if let Some(b) = &self.budget {
            if self.reserved > target {
                b.release(self.reserved - target);
                self.reserved = target;
            }
        }
    }

    fn spill_and_flush(&mut self) -> io::Result<PathBuf> {
        self.check_usable()?;
        if self.spill_file.is_none() {
            self.spill_to_file()?;
        }
        self.flush_spill_stream()?;
        Ok(self.spill_file.clone().expect("spilled"))
    }

    fn close(&mut self) -> io::Result<()> {
        if self.closed {
            return Ok(());
        }
        self.closed = true;
        self.memory_buffer = None;
        self.maybe_release_reserved();
        let out = self.spill_out.take();
        let raf = self.reader.take();
        // both, even if one fails; file deletion is tmp's
        let mut c = Closer::new();
        c.close(|| match out {
            Some(o) => o.discard_into_inner().close(),
            None => Ok(()),
        });
        c.close(|| {
            drop(raf);
            Ok(())
        });
        c.finish()
    }
}

/// Buffers a stream's bytes in memory up to a threshold (further with a
/// [`CacheMemoryBudget`]), then in a temp file. A shared handle: the owner,
/// the [`TemporaryResources`] it registers with and in-memory channels
/// (which pin the buffer and its reservation) refer to one cache.
#[derive(Clone)]
pub struct StreamCache {
    state: Arc<Mutex<State>>,
}

impl std::fmt::Debug for StreamCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StreamCache")
    }
}

impl StreamCache {
    /// Java `new StreamCache(tmp, suffix, budget)`.
    pub fn new(
        tmp: &TemporaryResources,
        suffix: Option<&str>,
        budget: Option<Arc<CacheMemoryBudget>>,
    ) -> Self {
        Self::with_threshold(tmp, suffix, DEFAULT_MEMORY_THRESHOLD, budget)
    }

    pub fn with_threshold(
        tmp: &TemporaryResources,
        suffix: Option<&str>,
        memory_threshold: usize,
        budget: Option<Arc<CacheMemoryBudget>>,
    ) -> Self {
        let state = Arc::new_cyclic(|weak| {
            Mutex::new(State {
                self_weak: weak.clone(),
                memory_threshold: memory_threshold as i64,
                tmp: tmp.clone(),
                budget,
                reserved: 0,
                channel_pins: 0,
                memory_buffer: Some(Arc::new(vec![0; memory_threshold.min(WINDOW_SIZE)])),
                memory_size: 0,
                suffix: suffix.unwrap_or("").to_string(),
                spill_file: None,
                reader: None,
                window: vec![0; WINDOW_SIZE],
                window_start: -1,
                window_length: 0,
                spill_out: None,
                total_size: 0,
                closed: false,
                failure: None,
            })
        });
        StreamCache { state }
    }

    pub fn append_byte(&self, b: u8) -> io::Result<()> {
        lock(&self.state).append(&[b])
    }

    pub fn append(&self, b: &[u8]) -> io::Result<()> {
        lock(&self.state).append(b)
    }

    /// The byte at `position`, `None` past the end (Java `-1`).
    pub fn read_at(&self, position: i64) -> io::Result<Option<u8>> {
        lock(&self.state).read_at(position)
    }

    /// Up to `b.len()` bytes from `position`; `None` past the end.
    pub fn read_at_into(&self, position: i64, b: &mut [u8]) -> io::Result<Option<usize>> {
        lock(&self.state).read_at_into(position, b)
    }

    /// Shrink an over-allocated buffer once the source is exhausted,
    /// returning reservation the content no longer needs.
    pub fn trim(&self) {
        lock(&self.state).trim()
    }

    /// The spill file, spilling now if needed; flushed.
    pub fn to_file(&self) -> io::Result<PathBuf> {
        lock(&self.state).spill_and_flush()
    }

    /// Append the rest of `remaining_source`, then [`to_file`](Self::to_file).
    pub fn to_file_from<S: InputStream + ?Sized>(
        &self,
        remaining_source: &mut S,
        suffix: Option<&str>,
    ) -> io::Result<PathBuf> {
        let mut s = lock(&self.state);
        s.suffix = suffix.unwrap_or("").to_string();
        let mut buffer = [0u8; 8192];
        loop {
            let n = read_retrying(remaining_source, &mut buffer)?;
            if n == 0 {
                break;
            }
            s.append(&buffer[..n])?;
        }
        s.spill_and_flush()
    }

    pub fn size(&self) -> i64 {
        lock(&self.state).total_size
    }

    /// The spill file, unless spilling failed.
    pub fn spill_file_path(&self) -> Option<PathBuf> {
        let s = lock(&self.state);
        if s.failure.is_none() {
            s.spill_file.clone()
        } else {
            None
        }
    }

    pub fn is_file_backed(&self) -> bool {
        let s = lock(&self.state);
        s.failure.is_none() && s.spill_file.is_some()
    }

    /// A channel over the in-memory content, pinning the buffer and its
    /// reservation until closed; `None` once closed or on disk.
    pub fn get_in_memory_seekable_byte_channel(&self) -> Option<SeekableByteChannel> {
        let mut s = lock(&self.state);
        if s.closed {
            return None;
        }
        let buf = s.memory_buffer.clone()?;
        s.channel_pins += 1;
        let size = s.memory_size;
        let state = self.state.clone();
        Some(SeekableByteChannel::memory_with(
            buf,
            size,
            Some(Box::new(move || {
                let mut s = lock(&state);
                s.channel_pins -= 1;
                s.maybe_release_reserved();
            })),
        ))
    }

    /// Idempotent. Keeps the reservation while a channel pins the buffer.
    pub fn close(&self) -> io::Result<()> {
        lock(&self.state).close()
    }

    /// A close action for [`TemporaryResources`] that does not keep the
    /// cache alive.
    pub(crate) fn closer(&self) -> impl FnOnce() -> io::Result<()> + Send + 'static {
        let weak = Arc::downgrade(&self.state);
        move || match weak.upgrade() {
            Some(s) => lock(&s).close(),
            None => Ok(()),
        }
    }
}

/// `StreamCache` as a stream from `offset` (Java's inner `CacheInputStream`).
impl StreamCache {
    pub fn input_stream_from(&self, offset: i64) -> CacheInputStream {
        CacheInputStream {
            cache: self.clone(),
            position: offset,
        }
    }
}

/// Java `StreamCache.CacheInputStream`.
#[derive(Debug)]
pub struct CacheInputStream {
    cache: StreamCache,
    position: i64,
}

impl Read for CacheInputStream {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        if self.position >= self.cache.size() {
            return Ok(0);
        }
        match self.cache.read_at_into(self.position, b)? {
            Some(n) => {
                self.position += n as i64;
                Ok(n)
            }
            None => Ok(0),
        }
    }
}

impl InputStream for CacheInputStream {
    fn read_byte(&mut self) -> io::Result<Option<u8>> {
        if self.position >= self.cache.size() {
            return Ok(None);
        }
        let b = self.cache.read_at(self.position)?;
        if b.is_some() {
            self.position += 1;
        }
        Ok(b)
    }
}
