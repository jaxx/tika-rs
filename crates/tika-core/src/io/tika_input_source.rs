// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io.TikaInputSource` (package-private in Java).

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use crate::io::CacheMemoryBudget;
use crate::io::channel::SeekableByteChannel;
use crate::java::io::InputStream;

/// The backing of a [`TikaInputStream`](crate::io::TikaInputStream): a byte
/// array, a file, a cached stream, a re-openable stream or a placeholder.
pub trait TikaInputSource: InputStream + Send {
    /// Move the read position; how far back depends on the source.
    fn seek_to(&mut self, position: i64) -> io::Result<()>;

    /// A file already holds the content (no spill needed).
    fn has_path(&self) -> bool;

    /// The file holding the content, if one exists, without creating one.
    fn materialized_path(&self) -> Option<PathBuf>;

    /// A file holding the content, spilling to a temp file if needed.
    /// `None` = Java `null` suffix (the source's own).
    fn get_path(&mut self, suffix: Option<&str>) -> io::Result<PathBuf>;

    /// Content length, `-1` if unknown.
    fn get_length(&self) -> i64;

    /// The length is measured, not declared.
    fn has_reliable_length(&self) -> bool;

    fn is_placeholder(&self) -> bool {
        false
    }

    /// Make the content re-readable from the start (call at position 0).
    fn enable_rewind(&mut self, budget: Option<Arc<CacheMemoryBudget>>) -> io::Result<()>;

    /// A channel over the whole content, independent of the read position.
    fn get_seekable_byte_channel(&mut self) -> io::Result<SeekableByteChannel>;

    /// Hold the whole content in memory if it fits.
    fn try_retain_in_memory(&mut self) -> io::Result<bool> {
        Ok(false)
    }

    /// Java `toString()` of the source (`Object.toString`: the class name;
    /// Java appends an identity hash).
    fn describe(&self) -> String;

    /// The `Content-Length` Java's `CachingSource` would have written into
    /// the caller's `Metadata` since the last call (see
    /// [`TikaInputStream::sync_metadata`](crate::io::TikaInputStream::sync_metadata)).
    fn take_pending_content_length(&mut self) -> Option<i64> {
        None
    }
}
