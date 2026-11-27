// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io.ReopenableSource`.

use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::io::channel::SeekableByteChannel;
use crate::io::{CacheMemoryBudget, TemporaryResources, TikaInputSource};
use crate::java::io::{
    BoxInputStream, BufferedInputStream, ByteArrayInputStream, FileInputStream, InputStream,
    io_utils_skip, io_utils_skip_fully, lock, read_retrying,
};

/// Content up to this size may be held in memory without a budget.
const IN_MEMORY_FLOOR: i64 = 1024 * 1024;
const MAX_BUFFERED_MARK: usize = 1024 * 1024;
const MAX_ARRAY_SIZE: i64 = i32::MAX as i64 - 8;

/// Java `IOSupplier<InputStream>`: opens the content from the start.
pub type Opener = Box<dyn FnMut() -> io::Result<BoxInputStream> + Send>;

/// The retained in-memory copy; shared with the channels that pin it and
/// the [`TemporaryResources`] that may drop it.
#[derive(Default)]
struct Retention {
    buffer: Option<Arc<Vec<u8>>>,
    length: usize,
    reservation: i64,
    channel_pins: i32,
    closed: bool,
    budget: Option<Arc<CacheMemoryBudget>>,
}

impl Retention {
    fn maybe_release(&mut self) {
        if (self.closed || self.buffer.is_none()) && self.channel_pins == 0 && self.reservation > 0
        {
            if let Some(b) = &self.budget {
                b.release(self.reservation);
            }
            self.reservation = 0;
        }
    }

    fn drop_retained(&mut self) {
        self.buffer = None;
        self.maybe_release();
    }
}

impl Drop for Retention {
    /// Not in Java: a reservation outliving every holder is returned.
    fn drop(&mut self) {
        if let Some(b) = &self.budget {
            b.release(self.reservation);
        }
    }
}

/// Content that can be opened again from the start (a fetcher, a file in a
/// container): reads stream from the opener; a reset past the buffered mark
/// re-opens and skips. Small content can be retained in memory; a path
/// spills to a temp file that then serves every read.
pub struct ReopenableSource {
    opener: Opener,
    tmp: Option<TemporaryResources>,
    suffix: Option<String>,
    length: i64,
    length_measured: bool,
    current_stream: Option<BoxInputStream>,
    position: i64,
    spilled_path: Option<PathBuf>,
    mark_position: i64,
    mark_in_stream: bool,
    retention: Arc<Mutex<Retention>>,
}

impl std::fmt::Debug for ReopenableSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReopenableSource")
            .field("length", &self.length)
            .field("position", &self.position)
            .field("spilled_path", &self.spilled_path)
            .finish()
    }
}

impl ReopenableSource {
    /// `length` is the declared length (`-1` unknown); `tmp` may be absent
    /// until a spill needs it (Java then fails with a `NullPointerException`).
    pub fn new(
        opener: Opener,
        tmp: Option<TemporaryResources>,
        length: i64,
        suffix: Option<&str>,
    ) -> Self {
        ReopenableSource {
            opener,
            tmp,
            suffix: suffix.map(str::to_string),
            length,
            length_measured: false,
            current_stream: None,
            position: 0,
            spilled_path: None,
            mark_position: -1,
            mark_in_stream: false,
            retention: Arc::new(Mutex::new(Retention::default())),
        }
    }

    fn tmp(&self) -> &TemporaryResources {
        self.tmp.as_ref().expect("TemporaryResources is null")
    }

    fn ensure_open(&mut self) -> io::Result<&mut BoxInputStream> {
        if self.current_stream.is_none() {
            let s = self.open_at(self.position)?;
            self.replace_stream(s);
        }
        Ok(self.current_stream.as_mut().expect("open"))
    }

    fn replace_stream(&mut self, stream: BoxInputStream) {
        self.current_stream = Some(stream);
        self.mark_in_stream = false;
    }

    fn open_at(&mut self, at: i64) -> io::Result<BoxInputStream> {
        let retained = {
            let r = lock(&self.retention);
            r.buffer.clone().map(|b| (b, r.length))
        };
        if let (Some((buf, len)), None) = (retained, &self.spilled_path) {
            let from = (at.max(0) as usize).min(len);
            return Ok(Box::new(ByteArrayInputStream::with_range(
                buf,
                from,
                len - from,
            )));
        }
        let raw: BoxInputStream = match &self.spilled_path {
            Some(p) => Box::new(FileInputStream::open(p)?),
            None => (self.opener)()?,
        };
        let mut input = BufferedInputStream::new(raw);
        if at > 0 {
            if let Err(e) = io_utils_skip_fully(&mut input, at) {
                let _ = input.close();
                return Err(e);
            }
        }
        Ok(Box::new(input))
    }

    fn close_current(&mut self) -> io::Result<()> {
        match self.current_stream.as_mut() {
            Some(s) => s.close(),
            None => Ok(()),
        }
    }

    fn retained_channel(&self) -> SeekableByteChannel {
        let mut r = lock(&self.retention);
        r.channel_pins += 1;
        let buf = r.buffer.clone().expect("retained");
        let len = r.length;
        let retention = self.retention.clone();
        SeekableByteChannel::memory_with(
            buf,
            len,
            Some(Box::new(move || {
                let mut r = lock(&retention);
                r.channel_pins -= 1;
                r.maybe_release();
            })),
        )
    }

    fn is_retained(&self) -> bool {
        lock(&self.retention).buffer.is_some()
    }

    fn may_fit_in_memory(&self) -> bool {
        let r = lock(&self.retention);
        self.length <= IN_MEMORY_FLOOR
            || r.budget.as_ref().is_some_and(|b| {
                b.max_bytes() - b.reserved_bytes() >= self.length - IN_MEMORY_FLOOR
            })
    }

    fn try_buffer_in_memory(&mut self) -> io::Result<bool> {
        let budget = lock(&self.retention).budget.clone();
        if self.length > MAX_ARRAY_SIZE || (self.length > IN_MEMORY_FLOOR && budget.is_none()) {
            return Ok(false);
        }
        let mut reserved_here: i64 = 0;
        let mut data = vec![0u8; 8192i64.max(self.length.min(IN_MEMORY_FLOOR)) as usize];
        let mut total = 0usize;
        let mut fits = false;
        let mut input = (self.opener)()?;
        // try-with-resources: the body, then close (its failure surfaces only
        // if the body succeeded), then the finally
        let body = (|| -> io::Result<()> {
            loop {
                if total == data.len() {
                    let Some(peek) = input.read_byte()? else {
                        fits = true;
                        break;
                    };
                    let mut new_capacity = MAX_ARRAY_SIZE.min((data.len() as i64 * 2).max(8192));
                    if new_capacity > IN_MEMORY_FLOOR {
                        match &budget {
                            None => new_capacity = IN_MEMORY_FLOOR,
                            Some(b) => {
                                let delta = new_capacity - (data.len() as i64).max(IN_MEMORY_FLOOR);
                                if delta > 0 {
                                    if b.try_reserve(delta) != delta {
                                        break;
                                    }
                                    reserved_here += delta;
                                }
                            }
                        }
                    }
                    if new_capacity <= data.len() as i64 {
                        break;
                    }
                    data.resize(new_capacity as usize, 0);
                    data[total] = peek;
                    total += 1;
                    continue;
                }
                let r = read_retrying(&mut input, &mut data[total..])?;
                if r == 0 {
                    fits = true;
                    break;
                }
                total += r;
            }
            Ok(())
        })();
        let closed = input.close();
        let result = body.and(closed);
        if !fits && reserved_here > 0 {
            if let Some(b) = &budget {
                b.release(reserved_here);
            }
        }
        result?;
        if !fits {
            return Ok(false);
        }
        if data.len() - total > 8192 {
            // Java Arrays.copyOf(data, max(total, 1))
            data.truncate(total.max(1));
            data.shrink_to_fit();
            let target = (data.len() as i64 - IN_MEMORY_FLOOR).max(0);
            if reserved_here > target {
                if let Some(b) = &budget {
                    b.release(reserved_here - target);
                }
                reserved_here = target;
            }
        }
        {
            let mut r = lock(&self.retention);
            r.buffer = Some(Arc::new(data));
            r.length = total;
            r.reservation = reserved_here;
        }
        if let Some(tmp) = &self.tmp {
            if reserved_here > 0 {
                let weak = Arc::downgrade(&self.retention);
                tmp.add_resource(move || {
                    if let Some(r) = weak.upgrade() {
                        lock(&r).drop_retained();
                    }
                    Ok(())
                });
            }
        }
        self.length = total as i64;
        self.length_measured = true;
        Ok(true)
    }
}

impl Read for ReopenableSource {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let n = self.ensure_open()?.read(b)?;
        self.position += n as i64;
        Ok(n)
    }
}

impl InputStream for ReopenableSource {
    fn read_byte(&mut self) -> io::Result<Option<u8>> {
        let b = self.ensure_open()?.read_byte()?;
        if b.is_some() {
            self.position += 1;
        }
        Ok(b)
    }

    fn skip(&mut self, n: i64) -> io::Result<i64> {
        let skipped = io_utils_skip(self.ensure_open()?, n)?;
        self.position += skipped;
        Ok(skipped)
    }

    fn available(&mut self) -> io::Result<usize> {
        self.ensure_open()?.available()
    }

    fn mark_supported(&self) -> bool {
        true
    }

    fn mark(&mut self, read_limit: usize) {
        self.mark_position = self.position;
        self.mark_in_stream = false;
        let retained = self.is_retained();
        if self.current_stream.is_none() && !retained {
            // a mark before the first read is the detector's usual first move
            if self.ensure_open().is_err() {
                return; // the reset re-opens instead
            }
        }
        if !retained {
            if let Some(s) = self.current_stream.as_mut() {
                s.mark(read_limit.min(MAX_BUFFERED_MARK));
                self.mark_in_stream = true;
            }
        }
    }

    fn reset(&mut self) -> io::Result<()> {
        if self.mark_position < 0 {
            return Err(io::Error::other("Mark not set"));
        }
        if self.mark_in_stream {
            if let Some(s) = self.current_stream.as_mut() {
                if s.reset().is_ok() {
                    self.position = self.mark_position;
                    return Ok(());
                }
            }
        }
        self.seek_to(self.mark_position)
    }

    fn close(&mut self) -> io::Result<()> {
        {
            let mut r = lock(&self.retention);
            r.closed = true;
            r.buffer = None;
            r.maybe_release();
        }
        self.close_current()
    }
}

impl TikaInputSource for ReopenableSource {
    fn seek_to(&mut self, new_position: i64) -> io::Result<()> {
        if new_position < 0 {
            return Err(io::Error::other(format!(
                "Cannot seek to negative position: {new_position}"
            )));
        }
        self.close_current()?;
        let s = self.open_at(new_position)?;
        self.replace_stream(s);
        self.position = new_position;
        Ok(())
    }

    fn materialized_path(&self) -> Option<PathBuf> {
        self.spilled_path.clone()
    }

    fn has_path(&self) -> bool {
        self.spilled_path.is_some()
    }

    fn get_path(&mut self, suffix: Option<&str>) -> io::Result<PathBuf> {
        if let Some(p) = &self.spilled_path {
            return Ok(p.clone());
        }
        let suffix = suffix.map(str::to_string).or_else(|| self.suffix.clone());
        let p = self
            .tmp()
            .create_temp_file(suffix.as_deref().unwrap_or(""))?;
        let mut out = self.tmp().new_output_stream(&p)?;
        let retained = {
            let r = lock(&self.retention);
            r.buffer.clone().map(|b| (b, r.length, r.channel_pins))
        };
        let body = match retained {
            Some((buf, len, pins)) => {
                let w = out.write_all(&buf[..len]);
                if w.is_ok() && pins == 0 {
                    lock(&self.retention).drop_retained(); // the file serves every read now
                }
                w
            }
            None => (|| {
                let mut input = (self.opener)()?;
                let copied = io::copy(&mut input, &mut out).map(|_| ());
                let closed = input.close();
                copied.and(closed)
            })(),
        };
        let closed = out.close();
        body.and(closed)?;
        self.length = std::fs::metadata(&p)?.len() as i64;
        self.spilled_path = Some(p.clone());
        self.length_measured = true;
        Ok(p)
    }

    fn get_length(&self) -> i64 {
        self.length
    }

    fn has_reliable_length(&self) -> bool {
        self.length_measured
    }

    fn enable_rewind(&mut self, budget: Option<Arc<CacheMemoryBudget>>) -> io::Result<()> {
        if self.position != 0 && !self.is_retained() && self.spilled_path.is_none() {
            return Err(io::Error::other(format!(
                "Cannot enable rewind: position is {}, must be 0. Call enableRewind() before reading.",
                self.position
            )));
        }
        let mut r = lock(&self.retention);
        if r.budget.is_none() {
            r.budget = budget;
        }
        Ok(())
    }

    fn try_retain_in_memory(&mut self) -> io::Result<bool> {
        if self.is_retained() {
            return Ok(true);
        }
        if self.spilled_path.is_some()
            || lock(&self.retention).closed
            || self.length > MAX_ARRAY_SIZE
        {
            return Ok(false);
        }
        if !self.may_fit_in_memory() || !self.try_buffer_in_memory()? {
            return Ok(false);
        }
        if self.current_stream.is_some() {
            self.close_current()?;
            let s = self.open_at(self.position)?;
            self.replace_stream(s);
        }
        Ok(true)
    }

    fn get_seekable_byte_channel(&mut self) -> io::Result<SeekableByteChannel> {
        if self.is_retained() {
            return Ok(self.retained_channel());
        }
        if self.spilled_path.is_none() && self.try_buffer_in_memory()? {
            return Ok(self.retained_channel());
        }
        SeekableByteChannel::open_file(&self.get_path(None)?)
    }

    fn describe(&self) -> String {
        "ReopenableSource".to_string()
    }
}
