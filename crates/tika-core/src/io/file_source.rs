// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io.FileSource`.

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::io::channel::SeekableByteChannel;
use crate::io::{CacheMemoryBudget, TikaInputSource};
use crate::java::io::{
    BufferedInputStream, FileInputStream, InputStream, io_utils_skip, io_utils_skip_fully,
};

/// Marks are held in the stream's buffer up to this many bytes; past it a
/// reset re-opens the file.
const MAX_BUFFERED_MARK: usize = 1024 * 1024;

/// Content in a file the caller owns (never deleted here).
#[derive(Debug)]
pub struct FileSource {
    path: PathBuf,
    length: i64,
    current_stream: BufferedInputStream<FileInputStream>,
    position: i64,
    mark_position: i64,
    mark_in_stream: bool,
}

impl FileSource {
    pub fn new(path: &Path) -> io::Result<Self> {
        let length = std::fs::metadata(path)?.len() as i64;
        Ok(FileSource {
            path: path.to_path_buf(),
            length,
            current_stream: BufferedInputStream::new(FileInputStream::open(path)?),
            position: 0,
            mark_position: -1,
            mark_in_stream: false,
        })
    }
}

impl Read for FileSource {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let n = self.current_stream.read(b)?;
        self.position += n as i64;
        Ok(n)
    }
}

impl InputStream for FileSource {
    fn read_byte(&mut self) -> io::Result<Option<u8>> {
        let b = self.current_stream.read_byte()?;
        if b.is_some() {
            self.position += 1;
        }
        Ok(b)
    }
    fn skip(&mut self, n: i64) -> io::Result<i64> {
        let skipped = io_utils_skip(&mut self.current_stream, n)?;
        self.position += skipped;
        Ok(skipped)
    }
    fn available(&mut self) -> io::Result<usize> {
        self.current_stream.available()
    }
    fn mark_supported(&self) -> bool {
        true
    }
    fn mark(&mut self, read_limit: usize) {
        self.mark_position = self.position;
        self.current_stream.mark(read_limit.min(MAX_BUFFERED_MARK));
        self.mark_in_stream = true;
    }
    fn reset(&mut self) -> io::Result<()> {
        if self.mark_position < 0 {
            return Err(io::Error::other("Mark not set"));
        }
        // within the limit the buffer holds the mark; otherwise re-open
        if self.mark_in_stream && self.current_stream.reset().is_ok() {
            self.position = self.mark_position;
            return Ok(());
        }
        self.seek_to(self.mark_position)
    }
    fn close(&mut self) -> io::Result<()> {
        self.current_stream.close()
    }
}

impl TikaInputSource for FileSource {
    fn seek_to(&mut self, new_position: i64) -> io::Result<()> {
        if new_position < 0 {
            return Err(io::Error::other(format!(
                "Cannot seek to negative position: {new_position}"
            )));
        }
        if new_position > self.length {
            return Err(io::Error::other(format!(
                "Cannot seek past end of file. Position: {new_position}, length: {}",
                self.length
            )));
        }
        self.current_stream.close()?;
        self.current_stream = BufferedInputStream::new(FileInputStream::open(&self.path)?);
        self.mark_in_stream = false;
        if new_position > 0 {
            io_utils_skip_fully(&mut self.current_stream, new_position)?;
        }
        self.position = new_position;
        Ok(())
    }
    fn has_path(&self) -> bool {
        true
    }
    fn materialized_path(&self) -> Option<PathBuf> {
        Some(self.path.clone())
    }
    fn get_path(&mut self, _suffix: Option<&str>) -> io::Result<PathBuf> {
        Ok(self.path.clone())
    }
    fn get_length(&self) -> i64 {
        self.length
    }
    fn has_reliable_length(&self) -> bool {
        true
    }
    fn enable_rewind(&mut self, _budget: Option<Arc<CacheMemoryBudget>>) -> io::Result<()> {
        Ok(())
    }
    fn get_seekable_byte_channel(&mut self) -> io::Result<SeekableByteChannel> {
        SeekableByteChannel::open_file(&self.path)
    }
    fn describe(&self) -> String {
        "FileSource".to_string()
    }
}
