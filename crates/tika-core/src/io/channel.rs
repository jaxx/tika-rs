// SPDX-License-Identifier: Apache-2.0

//! Java `SeekableByteChannel` as returned by `TikaInputStream`: a read-only
//! `FileChannel` or a `MemorySeekableByteChannel` (port of
//! `org.apache.tika.io.MemorySeekableByteChannel`).
//!
//! Read-only by type: Java's `write`/`truncate` (which throw
//! `NonWritableChannelException`) do not exist.

use std::fmt;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Deref;
use std::path::Path;
use std::sync::{Arc, Mutex, Weak};

use crate::java::io::lock;

/// Runs once when a memory channel closes (releases its pin on a buffer).
pub(crate) type OnClose = Box<dyn FnOnce() + Send>;

enum Kind {
    Memory {
        data: Arc<Vec<u8>>,
        len: usize,
        on_close: Option<OnClose>,
    },
    File(File),
}

struct State {
    /// `None` once closed.
    kind: Option<Kind>,
    position: u64,
    file_backed: bool,
}

impl State {
    fn close(&mut self) {
        if let Some(Kind::Memory {
            on_close: Some(f), ..
        }) = self.kind.take()
        {
            f();
        }
    }
}

impl Drop for State {
    /// Dropping the last handle closes the channel (Java leaks the pin).
    fn drop(&mut self) {
        self.close();
    }
}

fn closed_channel() -> io::Error {
    io::Error::other("Channel is closed (ClosedChannelException)")
}

/// A read-only seekable view of the whole content. Cloning shares the
/// channel (one position, one close), as Java shares the object.
#[derive(Clone)]
pub struct SeekableByteChannel {
    state: Arc<Mutex<State>>,
}

impl fmt::Debug for SeekableByteChannel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = lock(&self.state);
        f.debug_struct("SeekableByteChannel")
            .field("file_backed", &s.file_backed)
            .field("open", &s.kind.is_some())
            .field("position", &s.position)
            .finish()
    }
}

impl SeekableByteChannel {
    fn new(kind: Kind, file_backed: bool) -> Self {
        SeekableByteChannel {
            state: Arc::new(Mutex::new(State {
                kind: Some(kind),
                position: 0,
                file_backed,
            })),
        }
    }

    /// Java `FileChannel.open(path, READ)`.
    pub fn open_file(path: &Path) -> io::Result<Self> {
        Ok(Self::new(Kind::File(File::open(path)?), true))
    }

    /// Java `new MemorySeekableByteChannel(data, length)`: the first `len`
    /// bytes of `data`.
    pub fn memory(data: Arc<Vec<u8>>, len: usize) -> Self {
        Self::memory_with(data, len, None)
    }

    pub(crate) fn memory_with(data: Arc<Vec<u8>>, len: usize, on_close: Option<OnClose>) -> Self {
        assert!(len <= data.len(), "length {len} exceeds the buffer");
        Self::new(
            Kind::Memory {
                data,
                len,
                on_close,
            },
            false,
        )
    }

    /// Java `instanceof FileChannel`.
    pub fn is_file(&self) -> bool {
        lock(&self.state).file_backed
    }

    /// Java `instanceof MemorySeekableByteChannel`.
    pub fn is_memory(&self) -> bool {
        !self.is_file()
    }

    pub fn is_open(&self) -> bool {
        lock(&self.state).kind.is_some()
    }

    /// Idempotent; a memory channel releases its pin on the first close.
    pub fn close(&self) {
        lock(&self.state).close();
    }

    pub fn position(&self) -> io::Result<u64> {
        let s = lock(&self.state);
        s.kind.as_ref().ok_or_else(closed_channel)?;
        Ok(s.position)
    }

    /// Java `position(long)`: beyond the size is legal (reads then hit EOF).
    /// Panics on a negative position (Java `IllegalArgumentException`).
    pub fn set_position(&self, new_position: i64) -> io::Result<()> {
        let mut s = lock(&self.state);
        s.kind.as_ref().ok_or_else(closed_channel)?;
        if new_position < 0 {
            panic!("negative position: {new_position}");
        }
        s.position = new_position as u64;
        Ok(())
    }

    pub fn size(&self) -> io::Result<u64> {
        let s = lock(&self.state);
        match s.kind.as_ref().ok_or_else(closed_channel)? {
            Kind::Memory { len, .. } => Ok(*len as u64),
            Kind::File(f) => Ok(f.metadata()?.len()),
        }
    }

    /// Java `TikaInputStream.inMemoryContent(channel)`: the whole content of
    /// an open memory channel, independent of its position; `None` for a
    /// file channel; an error for a closed memory channel.
    pub fn in_memory_content(&self) -> io::Result<Option<ContentView>> {
        let s = lock(&self.state);
        if s.file_backed {
            return Ok(None);
        }
        match s.kind.as_ref().ok_or_else(closed_channel)? {
            Kind::Memory { data, len, .. } => Ok(Some(ContentView {
                data: data.clone(),
                len: *len,
            })),
            Kind::File(_) => Ok(None),
        }
    }

    /// A close action for [`TemporaryResources`](crate::io::TemporaryResources)
    /// that does not keep the channel alive.
    pub(crate) fn closer(&self) -> impl FnOnce() -> io::Result<()> + Send + 'static {
        let weak: Weak<Mutex<State>> = Arc::downgrade(&self.state);
        move || {
            if let Some(s) = weak.upgrade() {
                lock(&s).close();
            }
            Ok(())
        }
    }
}

impl Read for SeekableByteChannel {
    /// `Ok(0)` at or past the end (Java `-1`) and for an empty buffer.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut s = lock(&self.state);
        let pos = s.position;
        let n = match s.kind.as_mut().ok_or_else(closed_channel)? {
            Kind::Memory { data, len, .. } => {
                if pos >= *len as u64 {
                    return Ok(0);
                }
                let p = pos as usize;
                let n = buf.len().min(*len - p);
                buf[..n].copy_from_slice(&data[p..p + n]);
                n
            }
            Kind::File(f) => {
                f.seek(SeekFrom::Start(pos))?;
                f.read(buf)?
            }
        };
        s.position += n as u64;
        Ok(n)
    }
}

impl Seek for SeekableByteChannel {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let size = self.size()? as i64;
        let cur = self.position()? as i64;
        let target = match pos {
            SeekFrom::Start(p) => p as i64,
            SeekFrom::End(d) => size + d,
            SeekFrom::Current(d) => cur + d,
        };
        if target < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("negative position: {target}"),
            ));
        }
        self.set_position(target)?;
        Ok(target as u64)
    }
}

/// Java's read-only `ByteBuffer` view of a memory channel's content: exact
/// bounds, read-only by type, unaffected by the channel or stream moving.
#[derive(Clone)]
pub struct ContentView {
    data: Arc<Vec<u8>>,
    len: usize,
}

impl Deref for ContentView {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.data[..self.len]
    }
}

impl fmt::Debug for ContentView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ContentView({} bytes)", self.len)
    }
}
