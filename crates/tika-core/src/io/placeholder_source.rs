// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io.PlaceholderSource`.

use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::Arc;

use crate::io::channel::SeekableByteChannel;
use crate::io::{CacheMemoryBudget, TemporaryResources, TikaInputSource};
use crate::java::io::InputStream;

/// Empty content whose size describes nothing (`getLength() == -1`); used
/// when the real content is reached another way (an open container).
#[derive(Debug)]
pub struct PlaceholderSource {
    tmp: TemporaryResources,
    spilled_path: Option<PathBuf>,
}

impl PlaceholderSource {
    pub fn new(tmp: TemporaryResources) -> Self {
        PlaceholderSource {
            tmp,
            spilled_path: None,
        }
    }
}

impl Read for PlaceholderSource {
    fn read(&mut self, _b: &mut [u8]) -> io::Result<usize> {
        Ok(0)
    }
}

impl InputStream for PlaceholderSource {
    fn skip(&mut self, _n: i64) -> io::Result<i64> {
        Ok(0)
    }
    fn mark_supported(&self) -> bool {
        true
    }
    fn reset(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl TikaInputSource for PlaceholderSource {
    fn seek_to(&mut self, new_position: i64) -> io::Result<()> {
        if new_position != 0 {
            return Err(io::Error::other(format!(
                "Invalid seek position: {new_position} (empty source)"
            )));
        }
        Ok(())
    }
    fn has_path(&self) -> bool {
        self.spilled_path.is_some()
    }
    fn materialized_path(&self) -> Option<PathBuf> {
        self.spilled_path.clone()
    }
    fn get_path(&mut self, suffix: Option<&str>) -> io::Result<PathBuf> {
        if self.spilled_path.is_none() {
            self.spilled_path = Some(self.tmp.create_temp_file(suffix.unwrap_or(""))?);
        }
        Ok(self.spilled_path.clone().expect("spilled"))
    }
    fn get_length(&self) -> i64 {
        -1
    }
    fn has_reliable_length(&self) -> bool {
        false
    }
    fn is_placeholder(&self) -> bool {
        true
    }
    fn enable_rewind(&mut self, _budget: Option<Arc<CacheMemoryBudget>>) -> io::Result<()> {
        Ok(())
    }
    fn get_seekable_byte_channel(&mut self) -> io::Result<SeekableByteChannel> {
        Ok(SeekableByteChannel::memory(Arc::new(Vec::new()), 0))
    }
    fn describe(&self) -> String {
        "PlaceholderSource".to_string()
    }
}
