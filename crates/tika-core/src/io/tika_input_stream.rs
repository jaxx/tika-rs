// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io.TikaInputStream`.

use std::any::Any;
use std::fmt;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

use crate::io::byte_array_source::ByteArraySource;
use crate::io::caching_source::CachingSource;
use crate::io::channel::{ContentView, SeekableByteChannel};
use crate::io::file_source::FileSource;
use crate::io::filename_utils::get_suffix_from_path;
use crate::io::placeholder_source::PlaceholderSource;
use crate::io::reopenable_source::ReopenableSource;
use crate::io::temporary_resources::{ChargingOutputStream, Closer};
use crate::io::{CacheMemoryBudget, TempBytesBudget, TemporaryResources, TikaInputSource};
use crate::java::io::{BoxInputStream, InputStream, io_utils_skip};
use crate::java::java_is_blank;
use crate::metadata::{Metadata, http_headers, tika_core_properties};

const MAX_CONSECUTIVE_EOFS: i32 = 1000;

/// The stream every detector and parser reads: content from a byte array,
/// a file, a caller's stream or a re-openable opener, with mark/reset,
/// [`peek`](Self::peek), [`rewind`](Self::rewind), a temp-file
/// [`get_path`](Self::get_path) and a seekable channel view.
///
/// Dropping it closes it (Java's try-with-resources), ignoring any close
/// shield; an explicit [`close`](InputStream::close) honours the shield.
pub struct TikaInputStream {
    source: Box<dyn TikaInputSource>,
    tmp: TemporaryResources,
    position: i64,
    mark: i64,
    open_container: Option<(Box<dyn Any + Send>, &'static str)>,
    consecutive_eofs: i32,
    close_shield_depth: i32,
    suffix: String,
    override_length: i64,
    /// Identity for `TaggedInputStream`: marks this stream's I/O errors.
    tag: u64,
    /// Position and length, readable while the stream is borrowed.
    gauge: StreamGauge,
}

/// A read-only view of a [`TikaInputStream`]'s position and measured
/// length, for a component that watches the stream while a parser reads
/// it (Java's `SecureContentHandler` keeps the stream itself). A `Clone`
/// handle on state the stream updates.
#[derive(Debug, Clone, Default)]
pub struct StreamGauge(Arc<GaugeState>);

#[derive(Debug, Default)]
struct GaugeState {
    position: AtomicI64,
    /// The length when it is measured (`hasReliableLength`), else -1.
    reliable_length: AtomicI64,
}

impl StreamGauge {
    /// `getPosition()`.
    pub fn get_position(&self) -> i64 {
        self.0.position.load(Ordering::Relaxed)
    }

    /// `hasReliableLength()`.
    pub fn has_reliable_length(&self) -> bool {
        self.get_reliable_length() >= 0
    }

    /// The measured length, or -1.
    pub fn get_reliable_length(&self) -> i64 {
        self.0.reliable_length.load(Ordering::Relaxed)
    }
}

fn extension(metadata: Option<&Metadata>) -> String {
    metadata
        .and_then(|m| m.get(&tika_core_properties::RESOURCE_NAME_KEY))
        .map(|n| get_suffix_from_path(n).to_string())
        .unwrap_or_default()
}

fn declared_length(metadata: Option<&Metadata>) -> i64 {
    metadata
        .and_then(|m| m.get(&http_headers::CONTENT_LENGTH))
        .and_then(|cl| cl.parse::<i64>().ok())
        .unwrap_or(-1)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Source of [`TikaInputStream`] tags.
static NEXT_TAG: AtomicU64 = AtomicU64::new(1);

/// commons-io `TaggedIOException`: an I/O failure of one
/// [`TikaInputStream`], carried inside the `io::Error` the stream returns
/// (same kind, same message). Lets a caller tell the stream's failures
/// from a parser's own ([`TikaInputStream::is_cause_of`]).
#[derive(Debug)]
pub struct TaggedIoError {
    tag: u64,
    inner: io::Error,
}

impl fmt::Display for TaggedIoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.inner, f)
    }
}

impl std::error::Error for TaggedIoError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.inner)
    }
}

impl TaggedIoError {
    /// The original error inside a tagged one (`TaggedIOException.getCause()`);
    /// any other error as it is.
    pub fn untag(e: io::Error) -> io::Error {
        if e.get_ref().is_some_and(|r| r.is::<TaggedIoError>()) {
            let inner = e.into_inner().expect("checked above");
            return inner
                .downcast::<TaggedIoError>()
                .map(|t| t.inner)
                .unwrap_or_else(io::Error::other);
        }
        e
    }
}

impl TikaInputStream {
    fn new(source: Box<dyn TikaInputSource>, tmp: TemporaryResources, suffix: String) -> Self {
        let tis = TikaInputStream {
            source,
            tmp,
            position: 0,
            mark: -1,
            open_container: None,
            consecutive_eofs: 0,
            close_shield_depth: 0,
            suffix,
            override_length: -1,
            tag: NEXT_TAG.fetch_add(1, Ordering::Relaxed),
            gauge: StreamGauge::default(),
        };
        tis.sync_gauge();
        tis
    }

    // ========== factories ==========

    /// Java `get(InputStream, TemporaryResources, Metadata)`. A
    /// `TikaInputStream` is returned as-is. The stream is read through
    /// once unless [`enable_rewind`](Self::enable_rewind) is called first;
    /// `metadata` supplies the resource name (temp-file suffix) and a
    /// declared `Content-Length`. Without `tmp` a fresh one is used.
    pub fn from_stream<S: InputStream + Send + 'static>(
        stream: S,
        tmp: Option<TemporaryResources>,
        metadata: Option<&Metadata>,
    ) -> Self {
        let any: Box<dyn Any> = Box::new(stream);
        let stream = match any.downcast::<TikaInputStream>() {
            Ok(tis) => return *tis,
            Err(any) => *any.downcast::<S>().expect("same type"),
        };
        let tmp = tmp.unwrap_or_default();
        let ext = extension(metadata);
        let source = CachingSource::new(
            Box::new(stream),
            tmp.clone(),
            declared_length(metadata),
            metadata.is_some(),
            Some(&ext),
        );
        TikaInputStream::new(Box::new(source), tmp, ext)
    }

    /// Java `get(InputStream)`.
    pub fn get<S: InputStream + Send + 'static>(stream: S) -> Self {
        Self::from_stream(stream, None, None)
    }

    /// Java `get(IOSupplier<InputStream>, TemporaryResources, Metadata)`:
    /// content that can be opened again from the start. Without `tmp` a
    /// fresh one is used (Java keeps `null` and fails on a spill).
    pub fn from_opener<F, S>(
        mut opener: F,
        tmp: Option<TemporaryResources>,
        metadata: Option<&Metadata>,
    ) -> Self
    where
        F: FnMut() -> io::Result<S> + Send + 'static,
        S: InputStream + Send + 'static,
    {
        let tmp = tmp.unwrap_or_default();
        let ext = extension(metadata);
        let opener = Box::new(move || opener().map(|s| Box::new(s) as BoxInputStream));
        let source = ReopenableSource::new(
            opener,
            Some(tmp.clone()),
            declared_length(metadata),
            Some(&ext),
        );
        TikaInputStream::new(Box::new(source), tmp, ext)
    }

    /// Java `get(byte[])`.
    pub fn from_bytes(data: impl Into<Vec<u8>>) -> Self {
        Self::from_bytes_with(data, &mut Metadata::new())
    }

    /// Java `get(byte[], Metadata)`: sets `Content-Length`.
    pub fn from_bytes_with(data: impl Into<Vec<u8>>, metadata: &mut Metadata) -> Self {
        let data = data.into();
        metadata.set(
            &http_headers::CONTENT_LENGTH,
            data.len().to_string().as_str(),
        );
        let ext = extension(Some(metadata));
        let tmp = TemporaryResources::new();
        let source = ByteArraySource::new(data, tmp.clone());
        TikaInputStream::new(Box::new(source), tmp, ext)
    }

    /// Java `getPlaceholder()`: empty, with no length (`-1`).
    pub fn placeholder() -> Self {
        let tmp = TemporaryResources::new();
        TikaInputStream::new(
            Box::new(PlaceholderSource::new(tmp.clone())),
            tmp,
            String::new(),
        )
    }

    /// Java `get(Path)`.
    pub fn from_path(path: &Path) -> io::Result<Self> {
        Self::from_path_with(path, &mut Metadata::new())
    }

    /// Java `get(Path, Metadata)`: sets the resource name (if blank) and
    /// `Content-Length`.
    pub fn from_path_with(path: &Path, metadata: &mut Metadata) -> io::Result<Self> {
        Self::from_path_with_tmp(path, metadata, TemporaryResources::new())
    }

    /// Java `get(Path, Metadata, TemporaryResources)`.
    pub fn from_path_with_tmp(
        path: &Path,
        metadata: &mut Metadata,
        tmp: TemporaryResources,
    ) -> io::Result<Self> {
        let length = std::fs::metadata(path)?.len();
        let name = file_name(path);
        if java_is_blank(
            metadata
                .get(&tika_core_properties::RESOURCE_NAME_KEY)
                .unwrap_or(""),
        ) {
            metadata.set(&tika_core_properties::RESOURCE_NAME_KEY, name.as_str());
        }
        metadata.set(&http_headers::CONTENT_LENGTH, length.to_string().as_str());
        let ext = get_suffix_from_path(&name).to_string();
        let source = FileSource::new(path)?;
        Ok(TikaInputStream::new(Box::new(source), tmp, ext))
    }

    /// Java `getFromContainer(Object, long, Metadata)`: an empty stream
    /// carrying an already-open container and its length.
    pub fn from_container<T: Any + Send>(
        open_container: T,
        length: i64,
        metadata: &mut Metadata,
    ) -> Self {
        let mut tis = Self::from_bytes_with(Vec::new(), metadata);
        tis.set_open_container(open_container);
        tis.override_length = length;
        tis.sync_gauge();
        metadata.set(&http_headers::CONTENT_LENGTH, length.to_string().as_str());
        tis
    }

    // ========== TikaInputStream methods ==========

    fn after_read(&mut self, n: i64) -> io::Result<()> {
        if n != -1 {
            self.position += n;
            self.sync_gauge();
            self.consecutive_eofs = 0;
        } else {
            self.consecutive_eofs += 1;
            if self.consecutive_eofs > MAX_CONSECUTIVE_EOFS {
                return Err(io::Error::other(
                    "Read too many -1 (EOFs); there could be an infinite loop. If you think your \
                     file is not corrupt, please open an issue on Tika's JIRA",
                ));
            }
        }
        Ok(())
    }

    /// Fill `buffer` from the current position without consuming it;
    /// returns the bytes read (fewer only at the end). Replaces any mark.
    pub fn peek(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut n = 0;
        self.mark(buffer.len());
        // reset in finally: a failure mid-read must not leave the stream advanced
        let body = (|| -> io::Result<()> {
            while n < buffer.len() {
                let m = self.read(&mut buffer[n..])?;
                if m == 0 {
                    break;
                }
                n += m;
            }
            Ok(())
        })();
        let reset = self.reset();
        reset?;
        body?;
        Ok(n)
    }

    /// The container a parser already opened for this content, if any.
    pub fn get_open_container(&self) -> Option<&(dyn Any + Send)> {
        self.open_container.as_ref().map(|(c, _)| c.as_ref())
    }

    /// Typed [`get_open_container`](Self::get_open_container).
    pub fn open_container<T: Any>(&self) -> Option<&T> {
        self.open_container
            .as_ref()
            .and_then(|(c, _)| (c.as_ref() as &dyn Any).downcast_ref::<T>())
    }

    /// Java `setOpenContainer`. The container is dropped when the stream
    /// closes (Java closes it through the temp resources if `Closeable`).
    pub fn set_open_container<T: Any + Send>(&mut self, container: T) {
        self.open_container = Some((Box::new(container), std::any::type_name::<T>()));
    }

    /// Java `addCloseableResource`.
    pub fn add_closeable_resource(&self, f: impl FnOnce() -> io::Result<()> + Send + 'static) {
        self.tmp.add_resource(f);
    }

    /// A file already holds the content.
    pub fn has_file(&self) -> bool {
        self.source.has_path()
    }

    /// A file holding the content, spilling to a temp file (deleted on
    /// close) if needed. A stream-backed source spills only from position
    /// 0 unless [`enable_rewind`](Self::enable_rewind) was called first.
    pub fn get_path(&mut self) -> io::Result<PathBuf> {
        let path = self.source.get_path(Some(&self.suffix));
        self.sync_gauge();
        path
    }

    /// Java `getFile()`: the same as [`get_path`](Self::get_path).
    pub fn get_file(&mut self) -> io::Result<PathBuf> {
        self.get_path()
    }

    /// Java `getFileChannel()`: a file channel on [`get_path`](Self::get_path),
    /// closed with the stream.
    pub fn get_file_channel(&mut self) -> io::Result<SeekableByteChannel> {
        let channel = SeekableByteChannel::open_file(&self.get_path()?)?;
        self.tmp.add_resource(channel.closer());
        Ok(channel)
    }

    pub fn has_length(&self) -> bool {
        self.override_length >= 0 || self.source.get_length() != -1
    }

    /// The length is measured, not just declared.
    pub fn has_reliable_length(&self) -> bool {
        self.override_length >= 0
            || (self.source.has_reliable_length() && self.source.get_length() != -1)
    }

    /// The content length; an unknown length forces a spill to measure it
    /// (except for a placeholder, which stays `-1`).
    pub fn get_length(&mut self) -> io::Result<i64> {
        if self.override_length >= 0 {
            return Ok(self.override_length);
        }
        let mut len = self.source.get_length();
        if len == -1 && !self.source.is_placeholder() {
            self.get_path()?; // force a spill to get the length
            len = self.source.get_length();
            self.sync_gauge();
        }
        Ok(len)
    }

    pub fn get_position(&self) -> i64 {
        self.position
    }

    /// A [`StreamGauge`] on this stream.
    pub fn gauge(&self) -> StreamGauge {
        self.gauge.clone()
    }

    /// Publish the position and measured length to the gauge.
    fn sync_gauge(&self) {
        let g = &self.gauge.0;
        g.position.store(self.position, Ordering::Relaxed);
        let len = if !self.has_reliable_length() {
            -1
        } else if self.override_length >= 0 {
            self.override_length
        } else {
            self.source.get_length()
        };
        g.reliable_length.store(len, Ordering::Relaxed);
    }

    /// Make [`close`](InputStream::close) a no-op until a matching
    /// [`remove_close_shield`](Self::remove_close_shield).
    pub fn set_close_shield(&mut self) {
        self.close_shield_depth += 1;
    }

    /// Floored: an unmatched remove must not cancel a later caller's shield.
    pub fn remove_close_shield(&mut self) {
        if self.close_shield_depth > 0 {
            self.close_shield_depth -= 1;
        }
    }

    pub fn is_close_shield(&self) -> bool {
        self.close_shield_depth > 0
    }

    /// Back to position 0, clearing the mark. A stream-backed source needs
    /// [`enable_rewind`](Self::enable_rewind) before the first read.
    pub fn rewind(&mut self) -> io::Result<()> {
        self.source.seek_to(0)?;
        self.position = 0;
        self.sync_gauge();
        self.mark = -1;
        self.consecutive_eofs = 0;
        Ok(())
    }

    /// Charge temp files to `budget` (the first budget set wins).
    pub fn set_temp_budget(&self, budget: Option<Arc<TempBytesBudget>>) {
        self.tmp.set_temp_budget(budget);
    }

    /// Open `temp_file` for writing, charged to the temp budget.
    pub fn new_temp_output_stream(&self, temp_file: &Path) -> io::Result<ChargingOutputStream> {
        self.tmp.new_output_stream(temp_file)
    }

    pub fn delete_temp_file(&self, temp_file: &Path) -> io::Result<()> {
        self.tmp.delete_temp_file(temp_file)
    }

    /// Java `enableRewind()`.
    pub fn enable_rewind(&mut self) -> io::Result<()> {
        self.enable_rewind_with(None)
    }

    /// Make a stream-backed source re-readable (call at position 0); a
    /// budget lets its cache stay in memory past 1 MiB.
    pub fn enable_rewind_with(&mut self, budget: Option<Arc<CacheMemoryBudget>>) -> io::Result<()> {
        self.source.enable_rewind(budget)
    }

    /// A channel over the whole content, independent of the read position;
    /// closed with the stream.
    pub fn get_seekable_byte_channel(&mut self) -> io::Result<SeekableByteChannel> {
        let channel = self.source.get_seekable_byte_channel()?;
        // a caller that fails before closing it must not leak it
        self.tmp.add_resource(channel.closer());
        Ok(channel)
    }

    /// Hold the whole content in memory if it fits (or already is).
    pub fn try_retain_in_memory(&mut self) -> io::Result<bool> {
        self.source.try_retain_in_memory()
    }

    /// Java `inMemoryContent(channel)`.
    pub fn in_memory_content(channel: &SeekableByteChannel) -> io::Result<Option<ContentView>> {
        channel.in_memory_content()
    }

    /// Apply what Java's stream-backed source writes into the caller's
    /// `Metadata` when it measures the content (a spill or a channel): a
    /// `Content-Length`, only if still blank. Rust cannot keep the caller's
    /// `Metadata` borrowed, so whoever holds it calls this.
    pub fn sync_metadata(&mut self, metadata: &mut Metadata) {
        if let Some(len) = self.source.take_pending_content_length() {
            if java_is_blank(metadata.get(&http_headers::CONTENT_LENGTH).unwrap_or("")) {
                metadata.set(&http_headers::CONTENT_LENGTH, len.to_string().as_str());
            }
        }
    }

    /// `TaggedInputStream.isCauseOf`: did this stream fail with `e`?
    pub fn is_cause_of(&self, e: &crate::error::TikaError) -> bool {
        match e {
            crate::error::TikaError::Io(ioe) => ioe
                .get_ref()
                .and_then(|r| r.downcast_ref::<TaggedIoError>())
                .is_some_and(|t| t.tag == self.tag),
            _ => false,
        }
    }

    /// `TaggedInputStream.handleIOException`: tag an error of this stream;
    /// a Tika error carried through the stream (`TempLimitReached`) stays
    /// as it is, as Java's unchecked exceptions are not `IOException`s.
    fn tag_error(&self, e: io::Error) -> io::Error {
        if crate::error::TikaError::carried_by(&e).is_some()
            || e.get_ref().is_some_and(|r| r.is::<TaggedIoError>())
        {
            return e;
        }
        io::Error::new(
            e.kind(),
            TaggedIoError {
                tag: self.tag,
                inner: e,
            },
        )
    }

    /// The [`TemporaryResources`] this stream closes with.
    pub fn temporary_resources(&self) -> &TemporaryResources {
        &self.tmp
    }
}

impl Read for TikaInputStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.source.read(buf).map_err(|e| self.tag_error(e))?;
        let r = if n == 0 && !buf.is_empty() {
            -1
        } else {
            n as i64
        };
        self.after_read(r)?;
        Ok(n)
    }
}

impl InputStream for TikaInputStream {
    fn read_byte(&mut self) -> io::Result<Option<u8>> {
        let b = self.source.read_byte().map_err(|e| self.tag_error(e))?;
        self.after_read(if b.is_some() { 1 } else { -1 })?;
        Ok(b)
    }

    /// Skips by reading (`FileInputStream.skip` seeks past the end and
    /// reports the full count).
    fn skip(&mut self, n: i64) -> io::Result<i64> {
        if n <= 0 {
            return Ok(0);
        }
        let skipped = io_utils_skip(&mut *self.source, n).map_err(|e| self.tag_error(e))?;
        self.position += skipped;
        self.sync_gauge();
        Ok(skipped)
    }

    fn available(&mut self) -> io::Result<usize> {
        self.source.available().map_err(|e| self.tag_error(e))
    }

    fn mark_supported(&self) -> bool {
        true
    }

    fn mark(&mut self, read_limit: usize) {
        self.source.mark(read_limit);
        self.mark = self.position;
    }

    /// Back to the mark; the mark stays (repeated resets are allowed).
    fn reset(&mut self) -> io::Result<()> {
        if self.mark < 0 {
            return Err(io::Error::other("Resetting to invalid mark"));
        }
        self.source.reset().map_err(|e| self.tag_error(e))?;
        self.position = self.mark;
        self.sync_gauge();
        self.consecutive_eofs = 0;
        Ok(())
    }

    /// Closes the source and the temp resources (deleting temp files),
    /// unless shielded.
    fn close(&mut self) -> io::Result<()> {
        if self.close_shield_depth > 0 {
            return Ok(());
        }
        self.mark = -1;
        self.open_container = None;
        let mut c = Closer::new();
        c.close(|| self.source.close());
        c.close(|| self.tmp.close());
        c.finish().map_err(|e| self.tag_error(e))
    }
}

impl Drop for TikaInputStream {
    fn drop(&mut self) {
        self.close_shield_depth = 0;
        if let Err(e) = InputStream::close(self) {
            log::warn!("closing a dropped TikaInputStream failed: {e}");
        }
    }
}

impl fmt::Display for TikaInputStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TikaInputStream of ")?;
        match self.source.materialized_path() {
            Some(p) => write!(f, "{}", p.display())?,
            None => write!(f, "{}", self.source.describe())?,
        }
        if let Some((_, type_name)) = &self.open_container {
            write!(f, " (in {type_name})")?;
        }
        Ok(())
    }
}

impl fmt::Debug for TikaInputStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}
