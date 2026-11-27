// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io.ByteArraySource`.

use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::Arc;

use crate::io::channel::SeekableByteChannel;
use crate::io::{CacheMemoryBudget, TemporaryResources, TikaInputSource};
use crate::java::io::InputStream;

/// Content held in a byte array: always seekable; spilled to a temp file
/// only when a path is asked for.
#[derive(Debug)]
pub struct ByteArraySource {
    data: Arc<Vec<u8>>,
    tmp: TemporaryResources,
    position: usize,
    spilled_path: Option<PathBuf>,
    mark_position: Option<usize>,
}

impl ByteArraySource {
    pub fn new(data: impl Into<Vec<u8>>, tmp: TemporaryResources) -> Self {
        ByteArraySource {
            data: Arc::new(data.into()),
            tmp,
            position: 0,
            spilled_path: None,
            mark_position: None,
        }
    }
}

impl Read for ByteArraySource {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let to_read = b.len().min(self.data.len().saturating_sub(self.position));
        b[..to_read].copy_from_slice(&self.data[self.position..self.position + to_read]);
        self.position += to_read;
        Ok(to_read)
    }
}

impl InputStream for ByteArraySource {
    fn skip(&mut self, n: i64) -> io::Result<i64> {
        if n <= 0 {
            return Ok(0);
        }
        let to_skip = n.min((self.data.len() - self.position) as i64);
        self.position += to_skip as usize;
        Ok(to_skip)
    }
    fn available(&mut self) -> io::Result<usize> {
        Ok(self.data.len() - self.position)
    }
    fn mark_supported(&self) -> bool {
        true
    }
    fn mark(&mut self, _read_limit: usize) {
        self.mark_position = Some(self.position);
    }
    fn reset(&mut self) -> io::Result<()> {
        let m = self
            .mark_position
            .ok_or_else(|| io::Error::other("Mark not set"))?;
        self.position = m;
        Ok(())
    }
}

impl TikaInputSource for ByteArraySource {
    fn seek_to(&mut self, new_position: i64) -> io::Result<()> {
        let length = self.data.len();
        if new_position < 0 || new_position > length as i64 {
            return Err(io::Error::other(format!(
                "Invalid seek position: {new_position} (length: {length})"
            )));
        }
        self.position = new_position as usize;
        Ok(())
    }
    fn has_path(&self) -> bool {
        self.spilled_path.is_some()
    }
    fn materialized_path(&self) -> Option<PathBuf> {
        self.spilled_path.clone()
    }
    fn get_path(&mut self, suffix: Option<&str>) -> io::Result<PathBuf> {
        if let Some(p) = &self.spilled_path {
            return Ok(p.clone());
        }
        let p = self.tmp.create_temp_file(suffix.unwrap_or(""))?;
        let mut out = self.tmp.new_output_stream(&p)?;
        let r = out.write_all(&self.data);
        let c = out.close();
        r?;
        c?;
        self.spilled_path = Some(p.clone());
        Ok(p)
    }
    fn get_length(&self) -> i64 {
        self.data.len() as i64
    }
    fn has_reliable_length(&self) -> bool {
        true
    }
    fn enable_rewind(&mut self, _budget: Option<Arc<CacheMemoryBudget>>) -> io::Result<()> {
        Ok(())
    }
    fn get_seekable_byte_channel(&mut self) -> io::Result<SeekableByteChannel> {
        let len = self.data.len();
        Ok(SeekableByteChannel::memory(self.data.clone(), len))
    }
    fn try_retain_in_memory(&mut self) -> io::Result<bool> {
        Ok(true)
    }
    fn describe(&self) -> String {
        "ByteArraySource".to_string()
    }
}
