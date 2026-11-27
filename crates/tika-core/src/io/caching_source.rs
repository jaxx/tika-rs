// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io.CachingSource`.

use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::io::caching_input_stream::CachingInputStream;
use crate::io::channel::SeekableByteChannel;
use crate::io::temporary_resources::Closer;
use crate::io::{CacheMemoryBudget, StreamCache, TemporaryResources, TikaInputSource};
use crate::java::io::{
    BoxInputStream, BufferedInputStream, FileInputStream, InputStream, io_utils_skip,
    io_utils_skip_fully, lock,
};

type FileStream = BufferedInputStream<FileInputStream>;

fn stream_closed() -> io::Error {
    io::Error::other("Stream closed")
}

/// A caller's stream. Three modes, in order: *passthrough* (reads go
/// straight through a buffer; mark/reset is the buffer's), *caching* (after
/// [`enable_rewind`](TikaInputSource::enable_rewind): every byte is kept in
/// a [`StreamCache`]) and *file* (after a spill: reads come from the temp
/// file).
#[derive(Debug)]
pub struct CachingSource {
    tmp: TemporaryResources,
    /// Java `metadata != null`: a measured length is written back.
    stamp_metadata: bool,
    pending_content_length: Option<i64>,
    suffix: String,
    length: i64,
    length_measured: bool,
    passthrough_stream: Option<BufferedInputStream<BoxInputStream>>,
    passthrough_position: i64,
    caching_stream: Option<CachingInputStream>,
    spilled_path: Option<PathBuf>,
    /// Java `fileStream != null`.
    file_mode: bool,
    /// Shared so the [`TemporaryResources`] can close it.
    file_stream: Arc<Mutex<Option<FileStream>>>,
    file_position: i64,
    spilled_source: Option<BoxInputStream>,
    mark_position: i64,
}

impl CachingSource {
    /// `stamp_metadata` is Java's `metadata != null` (see
    /// [`TikaInputSource::take_pending_content_length`]).
    pub fn new(
        source: BoxInputStream,
        tmp: TemporaryResources,
        length: i64,
        stamp_metadata: bool,
        suffix: Option<&str>,
    ) -> Self {
        CachingSource {
            tmp,
            stamp_metadata,
            pending_content_length: None,
            suffix: suffix.unwrap_or("").to_string(),
            length,
            length_measured: false,
            // Java reuses a caller's BufferedInputStream; Rust always wraps
            passthrough_stream: Some(BufferedInputStream::new(source)),
            passthrough_position: 0,
            caching_stream: None,
            spilled_path: None,
            file_mode: false,
            file_stream: Arc::new(Mutex::new(None)),
            file_position: 0,
            spilled_source: None,
            mark_position: -1,
        }
    }

    fn with_file<T>(&self, f: impl FnOnce(&mut FileStream) -> io::Result<T>) -> io::Result<T> {
        let mut g = lock(&self.file_stream);
        f(g.as_mut().ok_or_else(stream_closed)?)
    }

    fn passthrough(&mut self) -> io::Result<&mut BufferedInputStream<BoxInputStream>> {
        self.passthrough_stream.as_mut().ok_or_else(stream_closed)
    }

    fn measured(&mut self, total: i64) {
        self.length = total;
        self.length_measured = true;
    }

    fn stamp(&mut self) {
        if self.stamp_metadata {
            self.pending_content_length = Some(self.length);
        }
    }

    fn open_file_stream(&self, position: i64) -> io::Result<()> {
        let path = self.spilled_path.as_ref().expect("spilled");
        let mut fs = BufferedInputStream::new(FileInputStream::open(path)?);
        if position > 0 {
            io_utils_skip_fully(&mut fs, position)?;
        }
        *lock(&self.file_stream) = Some(fs);
        Ok(())
    }
}

impl Read for CachingSource {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        if self.file_mode {
            let n = self.with_file(|f| f.read(b))?;
            self.file_position += n as i64;
            return Ok(n);
        }
        if let Some(c) = self.caching_stream.as_mut() {
            return c.read(b);
        }
        let n = self.passthrough()?.read(b)?;
        if n > 0 {
            self.passthrough_position += n as i64;
        } else if !b.is_empty() {
            self.measured(self.passthrough_position);
        }
        Ok(n)
    }
}

impl InputStream for CachingSource {
    fn read_byte(&mut self) -> io::Result<Option<u8>> {
        if self.file_mode {
            let b = self.with_file(|f| f.read_byte())?;
            if b.is_some() {
                self.file_position += 1;
            }
            return Ok(b);
        }
        if let Some(c) = self.caching_stream.as_mut() {
            return c.read_byte();
        }
        let b = self.passthrough()?.read_byte()?;
        if b.is_some() {
            self.passthrough_position += 1;
        } else {
            self.measured(self.passthrough_position);
        }
        Ok(b)
    }

    fn skip(&mut self, n: i64) -> io::Result<i64> {
        if self.file_mode {
            let skipped = self.with_file(|f| io_utils_skip(f, n))?;
            self.file_position += skipped;
            return Ok(skipped);
        }
        if let Some(c) = self.caching_stream.as_mut() {
            return c.skip(n);
        }
        let skipped = io_utils_skip(self.passthrough()?, n)?;
        self.passthrough_position += skipped;
        Ok(skipped)
    }

    fn available(&mut self) -> io::Result<usize> {
        if self.file_mode {
            return self.with_file(|f| f.available());
        }
        if let Some(c) = self.caching_stream.as_mut() {
            return c.available();
        }
        self.passthrough()?.available()
    }

    fn mark_supported(&self) -> bool {
        true
    }

    fn mark(&mut self, read_limit: usize) {
        if self.file_mode {
            self.mark_position = self.file_position;
            return;
        }
        if let Some(c) = &self.caching_stream {
            self.mark_position = c.position();
            return;
        }
        if let Some(p) = self.passthrough_stream.as_mut() {
            p.mark(read_limit);
        }
        self.mark_position = self.passthrough_position;
    }

    fn reset(&mut self) -> io::Result<()> {
        if self.mark_position < 0 {
            return Err(io::Error::other("Mark not set"));
        }
        if self.file_mode {
            return self.seek_to(self.mark_position);
        }
        if let Some(c) = self.caching_stream.as_mut() {
            return c.seek_to(self.mark_position);
        }
        self.passthrough()?.reset()?;
        self.passthrough_position = self.mark_position;
        Ok(())
    }

    fn close(&mut self) -> io::Result<()> {
        let mut c = Closer::new();
        c.close(|| match lock(&self.file_stream).as_mut() {
            Some(f) => f.close(),
            None => Ok(()),
        });
        c.close(|| match self.caching_stream.as_mut() {
            Some(s) => s.close(),
            None => Ok(()),
        });
        c.close(|| match self.passthrough_stream.as_mut() {
            Some(s) => s.close(),
            None => Ok(()),
        });
        c.close(|| match self.spilled_source.as_mut() {
            Some(s) => s.close(),
            None => Ok(()),
        });
        c.finish()
    }
}

impl TikaInputSource for CachingSource {
    fn enable_rewind(&mut self, budget: Option<Arc<CacheMemoryBudget>>) -> io::Result<()> {
        if self.caching_stream.is_some() || self.file_mode {
            return Ok(());
        }
        if self.passthrough_position != 0 {
            return Err(io::Error::other(format!(
                "Cannot enable rewind: position is {}, must be 0. Call enableRewind() before reading.",
                self.passthrough_position
            )));
        }
        let cache = StreamCache::new(&self.tmp, Some(&self.suffix), budget);
        self.tmp.add_resource(cache.closer());
        let passthrough = self.passthrough_stream.take().ok_or_else(stream_closed)?;
        self.caching_stream = Some(CachingInputStream::new(Box::new(passthrough), cache));
        Ok(())
    }

    fn get_seekable_byte_channel(&mut self) -> io::Result<SeekableByteChannel> {
        if let Some(p) = &self.spilled_path {
            return SeekableByteChannel::open_file(p);
        }
        if self.caching_stream.is_none() {
            if self.passthrough_position != 0 {
                return Err(io::Error::other(format!(
                    "Cannot create seekable view: position is {}, must be 0. Call enableRewind() before reading.",
                    self.passthrough_position
                )));
            }
            self.enable_rewind(None)?;
        }
        let channel = self
            .caching_stream
            .as_mut()
            .expect("caching")
            .get_seekable_byte_channel()?;
        self.length = channel.size()? as i64;
        self.length_measured = true;
        self.stamp();
        Ok(channel)
    }

    fn seek_to(&mut self, position: i64) -> io::Result<()> {
        if self.file_mode {
            if let Some(mut f) = lock(&self.file_stream).take() {
                f.close()?;
            }
            self.open_file_stream(position)?;
            self.file_position = position;
            return Ok(());
        }
        if let Some(c) = self.caching_stream.as_mut() {
            return c.seek_to(position);
        }
        if position != self.passthrough_position {
            return Err(io::Error::other(format!(
                "Cannot seek in passthrough mode. Call enableRewind() first. Current position: {}, requested: {position}",
                self.passthrough_position
            )));
        }
        Ok(())
    }

    fn materialized_path(&self) -> Option<PathBuf> {
        if let Some(p) = &self.spilled_path {
            return Some(p.clone());
        }
        self.caching_stream
            .as_ref()
            .and_then(CachingInputStream::complete_spill_file)
    }

    fn try_retain_in_memory(&mut self) -> io::Result<bool> {
        Ok(self.spilled_path.is_none()
            && self
                .caching_stream
                .as_ref()
                .is_some_and(|c| c.is_source_exhausted() && !c.is_file_backed()))
    }

    fn has_path(&self) -> bool {
        self.spilled_path.is_some()
            || self
                .caching_stream
                .as_ref()
                .is_some_and(CachingInputStream::is_file_backed)
    }

    fn get_path(&mut self, suffix: Option<&str>) -> io::Result<PathBuf> {
        if let Some(p) = &self.spilled_path {
            return Ok(p.clone());
        }
        if self.caching_stream.is_none() {
            if self.passthrough_position != 0 {
                return Err(io::Error::other(format!(
                    "Cannot spill to file: position is {}, must be 0. Call enableRewind() before reading if you need file access.",
                    self.passthrough_position
                )));
            }
            self.enable_rewind(None)?;
        }
        let caching = self.caching_stream.as_mut().expect("caching");
        let path = caching.spill_to_file(suffix)?;
        self.spilled_path = Some(path.clone());
        let current_position = caching.position();
        caching.close_cache_only()?;
        let caching = self.caching_stream.take().expect("caching");
        self.spilled_source = Some(caching.into_source());
        self.open_file_stream(0)?;
        let weak = Arc::downgrade(&self.file_stream);
        self.tmp.add_resource(move || {
            if let Some(slot) = weak.upgrade() {
                if let Some(f) = lock(&slot).as_mut() {
                    return f.close();
                }
            }
            Ok(())
        });
        self.file_mode = true;
        if current_position > 0 {
            self.with_file(|f| io_utils_skip_fully(f, current_position))?;
        }
        self.file_position = current_position;
        self.length = std::fs::metadata(&path)?.len() as i64;
        self.length_measured = true;
        self.stamp();
        Ok(path)
    }

    /// Java measures lazily inside `getLength()`; the result is the same
    /// computed without mutation.
    fn get_length(&self) -> i64 {
        if !self.length_measured {
            if let Some(c) = &self.caching_stream {
                if c.is_source_exhausted() {
                    return c.cached_size();
                }
            }
        }
        self.length
    }

    fn has_reliable_length(&self) -> bool {
        self.length_measured
            || self
                .caching_stream
                .as_ref()
                .is_some_and(CachingInputStream::is_source_exhausted)
    }

    fn describe(&self) -> String {
        "CachingSource".to_string()
    }

    fn take_pending_content_length(&mut self) -> Option<i64> {
        self.pending_content_length.take()
    }
}
