// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io.CachingInputStream`.

use std::io::{self, Read};
use std::path::PathBuf;

use crate::io::StreamCache;
use crate::io::channel::SeekableByteChannel;
use crate::io::temporary_resources::Closer;
use crate::java::io::{BoxInputStream, InputStream, read_retrying};

/// Reads a source once, keeping every byte in a [`StreamCache`] so any
/// position already read can be revisited.
#[derive(Debug)]
pub struct CachingInputStream {
    source: BoxInputStream,
    cache: StreamCache,
    position: i64,
    source_exhausted: bool,
    mark_position: i64,
}

impl CachingInputStream {
    pub fn new(source: BoxInputStream, cache: StreamCache) -> Self {
        CachingInputStream {
            source,
            cache,
            position: 0,
            source_exhausted: false,
            mark_position: -1,
        }
    }

    /// Drain the source, then a memory channel if the cache is in memory,
    /// else a file channel on the spill file.
    pub fn get_seekable_byte_channel(&mut self) -> io::Result<SeekableByteChannel> {
        self.drain_source_to_cache()?;
        if let Some(channel) = self.cache.get_in_memory_seekable_byte_channel() {
            return Ok(channel);
        }
        SeekableByteChannel::open_file(&self.cache.to_file()?)
    }

    fn drain_source_to_cache(&mut self) -> io::Result<()> {
        if self.source_exhausted {
            return Ok(());
        }
        let mut buffer = [0u8; 8192];
        loop {
            let n = read_retrying(&mut self.source, &mut buffer)?;
            if n == 0 {
                break;
            }
            self.cache.append(&buffer[..n])?;
        }
        self.source_exhausted = true;
        self.cache.trim();
        Ok(())
    }

    pub fn seek_to(&mut self, new_position: i64) -> io::Result<()> {
        if new_position < 0 {
            return Err(io::Error::other(format!(
                "Cannot seek to negative position: {new_position}"
            )));
        }
        if new_position > self.cache.size() {
            return Err(io::Error::other(format!(
                "Cannot seek past cached content. Position: {new_position}, cached: {}",
                self.cache.size()
            )));
        }
        self.position = new_position;
        Ok(())
    }

    pub fn position(&self) -> i64 {
        self.position
    }

    pub fn cached_size(&self) -> i64 {
        self.cache.size()
    }

    pub fn is_source_exhausted(&self) -> bool {
        self.source_exhausted
    }

    /// Append the unread rest of the source and return the spill file.
    pub fn spill_to_file(&mut self, suffix: Option<&str>) -> io::Result<PathBuf> {
        self.cache.to_file_from(&mut self.source, suffix)
    }

    pub fn is_file_backed(&self) -> bool {
        self.cache.is_file_backed()
    }

    /// The spill file once it holds the whole source.
    pub fn complete_spill_file(&self) -> Option<PathBuf> {
        if self.source_exhausted {
            self.cache.spill_file_path()
        } else {
            None
        }
    }

    pub fn close_cache_only(&self) -> io::Result<()> {
        self.cache.close()
    }

    /// Java `getSource()` after `closeCacheOnly()`: the source, still open.
    pub fn into_source(self) -> BoxInputStream {
        self.source
    }
}

impl Read for CachingInputStream {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        if b.is_empty() {
            return Ok(0);
        }
        let mut total_read = 0;
        let cache_size = self.cache.size();
        if self.position < cache_size {
            let available_in_cache = (b.len() as i64).min(cache_size - self.position) as usize;
            if let Some(n) = self
                .cache
                .read_at_into(self.position, &mut b[..available_in_cache])?
            {
                self.position += n as i64;
                total_read += n;
            }
        }
        if total_read < b.len() && !self.source_exhausted {
            let n = self.source.read(&mut b[total_read..])?;
            if n == 0 {
                self.source_exhausted = true;
                self.cache.trim();
            } else {
                self.cache.append(&b[total_read..total_read + n])?;
                self.position += n as i64;
                total_read += n;
            }
        }
        Ok(total_read)
    }
}

impl InputStream for CachingInputStream {
    fn read_byte(&mut self) -> io::Result<Option<u8>> {
        if self.position < self.cache.size() {
            let b = self.cache.read_at(self.position)?;
            if b.is_some() {
                self.position += 1;
            }
            return Ok(b);
        }
        if self.source_exhausted {
            return Ok(None);
        }
        match self.source.read_byte()? {
            None => {
                self.source_exhausted = true;
                self.cache.trim();
                Ok(None)
            }
            Some(b) => {
                self.cache.append_byte(b)?;
                self.position += 1;
                Ok(Some(b))
            }
        }
    }

    fn skip(&mut self, n: i64) -> io::Result<i64> {
        if n <= 0 {
            return Ok(0);
        }
        let mut skipped = 0;
        let cached = self.cache.size() - self.position;
        if cached > 0 {
            skipped = n.min(cached);
            self.position += skipped;
        }
        let mut buffer = [0u8; 8192];
        while skipped < n {
            let want = (buffer.len() as i64).min(n - skipped) as usize;
            let read = self.read(&mut buffer[..want])?;
            if read == 0 {
                break;
            }
            skipped += read as i64;
        }
        Ok(skipped)
    }

    fn available(&mut self) -> io::Result<usize> {
        let cached_available = self.cache.size() - self.position;
        if cached_available > 0 {
            return Ok(cached_available.min(i32::MAX as i64) as usize);
        }
        self.source.available()
    }

    fn mark_supported(&self) -> bool {
        true
    }

    fn mark(&mut self, _read_limit: usize) {
        self.mark_position = self.position;
    }

    fn reset(&mut self) -> io::Result<()> {
        if self.mark_position < 0 {
            return Err(io::Error::other("Mark not set"));
        }
        self.seek_to(self.mark_position)
    }

    fn close(&mut self) -> io::Result<()> {
        let mut c = Closer::new();
        c.close(|| self.source.close());
        c.close(|| self.cache.close());
        c.finish()
    }
}
