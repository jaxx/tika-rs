// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.digest.DigestSink` and `BufferingDigestSink`.

use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::digest::Digester;
use crate::io::TikaInputStream;
use crate::java::io::{ByteArrayInputStream, FileInputStream, create_temp_file};
use crate::metadata::Metadata;
use crate::parser::ParseContext;

/// What a sink publishes to, handed to it on [`DigestSink::close`]: Java
/// gives them to `digestSink(m, context)` and the sink holds them; here
/// the metadata stays free for the producer (a translator writes it while
/// it writes the sink).
pub type Publish<'m> = Option<(&'m mut Metadata, &'m ParseContext)>;

/// The part of a [`DigestSink`] a digester provides (Java: the abstract
/// methods of `DigestSink`).
pub trait DigestSinkBody {
    /// `write(b, off, len)`: digest these bytes. The sink is open.
    fn write(&mut self, buf: &[u8], control: &mut SinkControl) -> io::Result<()>;

    /// `finish(publish)`: called once, from the first close. Release
    /// resources either way; set the metadata only when publishing.
    fn finish(&mut self, publish: Publish<'_>) -> io::Result<()>;
}

/// Lets a [`DigestSinkBody`] close its own sink from `write`, as a Java
/// sink may call `close()` on itself.
#[derive(Debug, Default)]
pub struct SinkControl {
    close: bool,
}

impl SinkControl {
    /// `close()` from inside `write`: the sink closes, unpublished, once
    /// the write returns.
    pub fn close(&mut self) {
        self.close = true;
    }
}

/// `DigestSink`: bytes written to it are digested, and the values reach
/// the metadata only if the producer calls [`commit`](Self::commit)
/// before [`close`](Self::close).
///
/// - [`close`](Self::close) releases resources either way and publishes
///   only if committed; it is idempotent.
/// - [`commit`](Self::commit) after close panics (Java's
///   `IllegalStateException`).
/// - Writing after close is an I/O error.
/// - Dropping an unclosed sink releases it without publishing (Java
///   would leak it).
pub struct DigestSink<'a> {
    body: Box<dyn DigestSinkBody + 'a>,
    committed: bool,
    closed: bool,
}

impl<'a> DigestSink<'a> {
    pub fn new(body: impl DigestSinkBody + 'a) -> Self {
        DigestSink {
            body: Box::new(body),
            committed: false,
            closed: false,
        }
    }

    /// `commit()`: the content is complete, so close publishes it.
    /// Idempotent. Panics on a closed sink.
    pub fn commit(&mut self) {
        if self.closed {
            panic!("cannot commit a closed digest sink");
        }
        self.committed = true;
    }

    /// `close()`: releases the sink, and sets the values on `metadata`
    /// if it was committed. Idempotent.
    pub fn close(&mut self, metadata: &mut Metadata, context: &ParseContext) -> io::Result<()> {
        if self.closed {
            return Ok(());
        }
        self.closed = true;
        let publish = if self.committed {
            Some((metadata, context))
        } else {
            None
        };
        self.body.finish(publish)
    }

    /// Closes without publishing, committed or not: what a close of an
    /// uncommitted Java sink does. Idempotent.
    pub fn release(&mut self) -> io::Result<()> {
        if self.closed {
            return Ok(());
        }
        self.closed = true;
        self.body.finish(None)
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// `ensureOpen()`.
    fn ensure_open(&self) -> io::Result<()> {
        if self.closed {
            return Err(io::Error::other("digest sink is closed"));
        }
        Ok(())
    }
}

impl Write for DigestSink<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.ensure_open()?;
        let mut control = SinkControl::default();
        self.body.write(buf, &mut control)?;
        if control.close {
            // Java: close() with nothing committed yet publishes nothing
            self.release()?;
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for DigestSink<'_> {
    fn drop(&mut self) {
        if !self.closed
            && let Err(e) = self.release()
        {
            log::warn!("could not release a digest sink: {e}");
        }
    }
}

/// `BufferingDigestSink.MEMORY_THRESHOLD`: content past this many bytes
/// is buffered in a temp file.
pub const MEMORY_THRESHOLD: usize = 1024 * 1024;

/// `BufferingDigestSink`: the [`Digester::digest_sink`] default. Buffers
/// what is written (in memory up to [`MEMORY_THRESHOLD`], then in an
/// `apache-tika-*.tmp` file) and runs the digester's `digest` over it on
/// a committed close.
pub(crate) struct BufferingDigestSink<'a, D: Digester + ?Sized> {
    digester: &'a D,
    memory: Vec<u8>,
    spill: Option<(PathBuf, File)>,
}

impl<'a, D: Digester + ?Sized> BufferingDigestSink<'a, D> {
    pub(crate) fn new(digester: &'a D) -> Self {
        BufferingDigestSink {
            digester,
            memory: Vec::new(),
            spill: None,
        }
    }
}

/// Deletes the spill file when dropped, whatever happened (Java's
/// `finally`); a failed delete is logged, not raised.
struct DeleteOnDrop(Option<PathBuf>);

impl Drop for DeleteOnDrop {
    fn drop(&mut self) {
        if let Some(path) = &self.0
            && let Err(e) = std::fs::remove_file(path)
            && e.kind() != io::ErrorKind::NotFound
        {
            log::warn!("could not delete {}: {e}", path.display());
        }
    }
}

impl<D: Digester + ?Sized> DigestSinkBody for BufferingDigestSink<'_, D> {
    fn write(&mut self, buf: &[u8], _control: &mut SinkControl) -> io::Result<()> {
        if self.spill.is_none() && self.memory.len() + buf.len() > MEMORY_THRESHOLD {
            // commons-io DeferredFileOutputStream: switch once the count
            // would pass the threshold
            let path = create_temp_file(None, "apache-tika-", ".tmp")?;
            let mut file = File::create(&path)?;
            file.write_all(&self.memory)?;
            self.memory = Vec::new();
            self.spill = Some((path, file));
        }
        match &mut self.spill {
            Some((_, file)) => file.write_all(buf),
            None => {
                self.memory.extend_from_slice(buf);
                Ok(())
            }
        }
    }

    fn finish(&mut self, publish: Publish<'_>) -> io::Result<()> {
        let (spilled, file) = match self.spill.take() {
            Some((path, file)) => (Some(path), Some(file)),
            None => (None, None),
        };
        let _delete = DeleteOnDrop(spilled.clone());
        if let Some(mut file) = file {
            file.flush()?;
        }
        let Some((metadata, context)) = publish else {
            return Ok(());
        };
        // a re-openable source, so the digester's rewind re-opens it
        let mut tis = match spilled {
            None => {
                let data = Arc::new(std::mem::take(&mut self.memory));
                TikaInputStream::from_opener(
                    move || {
                        Ok(ByteArrayInputStream::with_range(
                            Arc::clone(&data),
                            0,
                            usize::MAX,
                        ))
                    },
                    None,
                    None,
                )
            }
            Some(path) => TikaInputStream::from_opener(
                move || FileInputStream::open(Path::new(&path)),
                None,
                None,
            ),
        };
        self.digester.digest(&mut tis, metadata, context)
    }
}
