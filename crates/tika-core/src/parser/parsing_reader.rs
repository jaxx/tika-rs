// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.ParsingReader`.

use std::fmt;
use std::io::{self, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

use crate::error::TikaError;
use crate::io::TikaInputStream;
use crate::java::io::Writer;
use crate::metadata::{Metadata, tika_core_properties};
use crate::parser::{AutoDetectParser, ParseContext, Parser};
use crate::sax::BodyContentHandler;

/// What the parsing task sends down the pipe.
enum Message {
    Text(String),
    /// The parse is over: what it failed with (Java's `throwable`), and the
    /// metadata and context it filled.
    End {
        failure: Option<TikaError>,
        metadata: Box<Metadata>,
        context: Box<ParseContext>,
    },
}

/// Chunks in flight between the parsing thread and the reader; the writer
/// blocks when they are full (Java: the 1024-char pipe buffer).
const PIPE_CHUNKS: usize = 16;

/// The write end of the pipe (Java `PipedWriter`).
struct PipeWriter {
    tx: SyncSender<Message>,
}

impl Writer for PipeWriter {
    fn write_str(&mut self, s: &str) -> io::Result<()> {
        if s.is_empty() {
            return Ok(());
        }
        // a closed reader makes the next write fail, which stops the parse
        self.tx
            .send(Message::Text(s.to_string()))
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "Pipe closed"))
    }
}

/// The work the executor runs (Java's `ParsingTask` as a `Runnable`).
pub type ParsingTask = Box<dyn FnOnce() + Send + 'static>;

/// `ParsingReader`: the body text of a document, parsed on a background
/// thread and read as a stream. Text arrives as the parser produces it
/// (a [`BodyContentHandler`] writing into a bounded pipe).
///
/// Bytes read through [`Read`] are UTF-8; [`read_char`](Self::read_char) is
/// Java's `read()`. A parse failure is reported by the read that reaches it
/// (after the text sent before it), as an `io::Error` that carries the
/// `TikaError` (`?` into `TikaError` restores it); a `ZeroByteFile` failure
/// reads as the end of the text, as in Java.
pub struct ParsingReader {
    rx: Option<Receiver<Message>>,
    /// Text received and not yet read, from `pos`.
    buffer: String,
    pos: usize,
    /// The failure to report once `buffer` is read; after it is reported,
    /// its kind and message.
    failure: Option<TikaError>,
    reported: Option<(io::ErrorKind, String)>,
    metadata: Option<Metadata>,
    context: Option<ParseContext>,
}

impl fmt::Debug for ParsingReader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParsingReader")
            .field("buffered", &(self.buffer.len() - self.pos))
            .field("finished", &self.metadata.is_some())
            .finish_non_exhaustive()
    }
}

/// `getMetadata(name, context)`.
fn named_metadata(name: Option<&str>, context: &ParseContext) -> Metadata {
    let mut metadata = Metadata::new_instance(Some(context));
    if let Some(name) = name.filter(|n| !n.is_empty()) {
        metadata.set(&tika_core_properties::RESOURCE_NAME_KEY, name);
    }
    metadata
}

impl ParsingReader {
    /// `new ParsingReader(stream)`: an [`AutoDetectParser`].
    pub fn new(stream: TikaInputStream) -> io::Result<Self> {
        Self::auto_detect(stream, None)
    }

    /// `new ParsingReader(stream, name)`: an [`AutoDetectParser`], with
    /// `name` as the resource name.
    pub fn with_name(stream: TikaInputStream, name: &str) -> io::Result<Self> {
        Self::auto_detect(stream, Some(name))
    }

    /// `new ParsingReader(path)` / `new ParsingReader(file)`: the file, named
    /// by its file name.
    pub fn from_path(path: &Path) -> io::Result<Self> {
        let stream = TikaInputStream::from_path(path)?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Self::with_name(stream, &name)
    }

    fn auto_detect(stream: TikaInputStream, name: Option<&str>) -> io::Result<Self> {
        let parser: Arc<dyn Parser> = Arc::new(AutoDetectParser::new());
        let mut context = ParseContext::new();
        // Java sets this after the task has started; the auto-detect parser
        // sets itself when it is missing, so the parse is the same
        context.set::<Arc<dyn Parser>>(Some(Arc::clone(&parser)));
        let metadata = named_metadata(name, &context);
        Self::with_parser(parser, stream, metadata, context)
    }

    /// `new ParsingReader(parser, stream, metadata, context)`: the parse runs
    /// on a new thread named `Apache Tika: <resource name>` (or `Apache
    /// Tika`).
    pub fn with_parser(
        parser: Arc<dyn Parser>,
        stream: TikaInputStream,
        metadata: Metadata,
        context: ParseContext,
    ) -> io::Result<Self> {
        let name = match metadata.get(&tika_core_properties::RESOURCE_NAME_KEY) {
            Some(name) => format!("Apache Tika: {name}"),
            None => "Apache Tika".to_string(),
        };
        let mut spawn_error = None;
        let reader = Self::with_executor(parser, stream, metadata, context, |task| {
            // Java's daemon thread: never joined
            if let Err(e) = std::thread::Builder::new().name(name).spawn(task) {
                spawn_error = Some(e);
            }
        });
        match spawn_error {
            Some(e) => Err(e),
            None => reader,
        }
    }

    /// `new ParsingReader(parser, stream, metadata, context, executor)`: the
    /// executor must run the task on another thread, since this one waits
    /// for the first text (TIKA-203). The metadata and context come back
    /// through [`metadata`](Self::metadata) and
    /// [`into_parts`](Self::into_parts).
    pub fn with_executor(
        parser: Arc<dyn Parser>,
        stream: TikaInputStream,
        metadata: Metadata,
        context: ParseContext,
        executor: impl FnOnce(ParsingTask),
    ) -> io::Result<Self> {
        let (tx, rx) = sync_channel(PIPE_CHUNKS);
        let task: ParsingTask = Box::new(move || {
            let mut stream = stream;
            let mut metadata = metadata;
            let mut context = context;
            let writer = PipeWriter { tx: tx.clone() };
            // Java catches every Throwable
            let outcome = catch_unwind(AssertUnwindSafe(|| {
                let mut handler = BodyContentHandler::with_writer(writer);
                parser.parse(&mut stream, &mut handler, &mut metadata, &mut context)
            }));
            let failure = match outcome {
                Ok(Ok(())) => None,
                Ok(Err(e)) => Some(e),
                Err(payload) => Some(TikaError::from_panic(&*payload)),
            };
            // the stream closes before the pipe (Java's try-with-resources)
            drop(stream);
            // a closed reader no longer wants the end either
            let _ = tx.send(Message::End {
                failure,
                metadata: Box::new(metadata),
                context: Box::new(context),
            });
        });
        executor(task);
        let mut reader = ParsingReader {
            rx: Some(rx),
            buffer: String::new(),
            pos: 0,
            failure: None,
            reported: None,
            metadata: None,
            context: None,
        };
        // TIKA-203: buffer the first text, so the parser has gone as far
        // as its first output (or the end) before the caller reads
        reader.receive();
        Ok(reader)
    }

    /// Waits for the next message; false at the end of the parse.
    fn receive(&mut self) -> bool {
        let Some(rx) = &self.rx else {
            return false;
        };
        match rx.recv() {
            Ok(Message::Text(text)) => {
                if self.pos == self.buffer.len() {
                    self.buffer = text;
                    self.pos = 0;
                } else {
                    self.buffer.push_str(&text);
                }
                true
            }
            Ok(Message::End {
                failure,
                metadata,
                context,
            }) => {
                self.failure = failure;
                self.metadata = Some(*metadata);
                self.context = Some(*context);
                self.rx = None;
                false
            }
            Err(_) => {
                // the task was dropped without running or ending
                self.failure = Some(TikaError::Io(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "Write end dead",
                )));
                self.rx = None;
                false
            }
        }
    }

    /// Fills the buffer; `Ok(false)` at the end of the text.
    fn fill(&mut self) -> io::Result<bool> {
        while self.pos == self.buffer.len() {
            if !self.receive() {
                return self.finish().map(|()| false);
            }
        }
        Ok(true)
    }

    /// Java's `read` once the pipe is drained: the failure, if any.
    fn finish(&mut self) -> io::Result<()> {
        if let Some((kind, message)) = &self.reported {
            return Err(io::Error::new(*kind, message.clone()));
        }
        match self.failure.take() {
            None | Some(TikaError::ZeroByteFile { .. }) => Ok(()),
            Some(failure) => {
                let e = failure.into_io_error();
                self.reported = Some((e.kind(), e.to_string()));
                Err(e)
            }
        }
    }

    /// `read()`: the next char, `None` at the end.
    pub fn read_char(&mut self) -> io::Result<Option<char>> {
        if !self.fill()? {
            return Ok(None);
        }
        if !self.buffer.is_char_boundary(self.pos) {
            // a byte read stopped inside this char
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "read_char inside a UTF-8 sequence",
            ));
        }
        let c = self.buffer[self.pos..].chars().next().expect("filled");
        self.pos += c.len_utf8();
        Ok(Some(c))
    }

    /// The document's metadata once the parse is over: reads (and keeps,
    /// for later reads) the rest of the text first. Java's caller holds
    /// the metadata object and sees it fill as the parse goes.
    pub fn metadata(&mut self) -> &Metadata {
        while self.receive() {}
        self.metadata.get_or_insert_with(Metadata::new)
    }

    /// The metadata and context after the parse (reads the rest of the
    /// text, which is dropped). `None` if the task never ended.
    pub fn into_parts(mut self) -> Option<(Metadata, ParseContext)> {
        while self.receive() {}
        Some((self.metadata.take()?, self.context.take()?))
    }

    /// `close()`: closes the read end. A parse still running fails at its
    /// next write and stops.
    pub fn close(&mut self) {
        self.rx = None;
        self.buffer.clear();
        self.pos = 0;
    }
}

impl Read for ParsingReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || !self.fill()? {
            return Ok(0);
        }
        let available = &self.buffer.as_bytes()[self.pos..];
        let n = available.len().min(buf.len());
        buf[..n].copy_from_slice(&available[..n]);
        self.pos += n;
        Ok(n)
    }
}
