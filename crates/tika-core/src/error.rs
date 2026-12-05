// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.exception`: every Tika exception, plus the
//! `IOException` / `SAXException` that flow through Java's parse methods,
//! as one [`TikaError`] enum.
//!
//! Java's class hierarchy becomes predicates: [`TikaError::is_tika_exception`]
//! is `instanceof TikaException`, [`TikaError::is_io_exception`] is
//! `instanceof IOException`, and so on. [`TikaError::java_class_name`] and
//! [`TikaError::java_to_string`] give the names Java prints in stack traces
//! (which Tika stores in `tk:exception:*` metadata).
//!
//! Java's unchecked limit exceptions (`EmbeddedLimitReachedException`,
//! `TempLimitReachedException`) are data-dependent, so they are variants
//! here too, not panics. `RuntimeSAXException` (a checked-to-unchecked
//! wrapper) has no Rust counterpart: a SAX error is just [`TikaError::Sax`].

use std::error::Error;
use std::fmt;

/// A boxed underlying cause (Java `Throwable cause`).
pub type BoxError = Box<dyn Error + Send + Sync + 'static>;

/// An `IOException` subclass, carried inside [`TikaError::Io`] so that
/// [`TikaError::java_class_name`] names it (e.g.
/// `java.io.UnsupportedEncodingException`); it stays an `IOException`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JavaIoException {
    pub class_name: &'static str,
    pub message: String,
}

impl fmt::Display for JavaIoException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl Error for JavaIoException {}

impl JavaIoException {
    /// The `TikaError::Io` carrying it.
    pub fn into_error(self) -> TikaError {
        TikaError::Io(std::io::Error::other(self))
    }
}

/// `Result` with [`TikaError`].
pub type Result<T, E = TikaError> = std::result::Result<T, E>;

const ACCESS_PERMISSION_MESSAGE: &str = "Unable to process: content extraction is not allowed";
const ENCRYPTED_MESSAGE: &str = "Unable to process: document is encrypted";
/// `TikaTimeoutException.UNKNOWN`.
const UNKNOWN_MILLIS: i64 = -1;
/// `WriteLimitReachedException.MAX_DEPTH`: guard against cyclic causes.
const MAX_CAUSE_DEPTH: usize = 100;

/// Which embedded-document limit was hit (Java
/// `EmbeddedLimitReachedException.LimitType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EmbeddedLimitType {
    MaxDepth,
    MaxCount,
    Deadline,
    MaxUnpackBytes,
}

impl fmt::Display for EmbeddedLimitType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            EmbeddedLimitType::MaxDepth => "MAX_DEPTH",
            EmbeddedLimitType::MaxCount => "MAX_COUNT",
            EmbeddedLimitType::Deadline => "DEADLINE",
            EmbeddedLimitType::MaxUnpackBytes => "MAX_UNPACK_BYTES",
        })
    }
}

fn embedded_limit_message(t: EmbeddedLimitType, limit: i64) -> String {
    match t {
        EmbeddedLimitType::MaxDepth => format!("Max embedded depth reached: {limit}"),
        EmbeddedLimitType::MaxCount => format!("Max embedded count reached: {limit}"),
        EmbeddedLimitType::Deadline => {
            format!("Task deadline reached: totalTaskTimeoutMillis={limit}")
        }
        EmbeddedLimitType::MaxUnpackBytes => {
            format!("Max unpack bytes reached: maxUnpackBytes={limit}")
        }
    }
}

/// Every error Tika code can raise. `Display` is Java's `getMessage()`.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum TikaError {
    /// `TikaException` itself.
    #[error("{message}")]
    Tika {
        message: String,
        source: Option<BoxError>,
    },
    /// `AccessPermissionException`.
    #[error("{message}")]
    AccessPermission {
        message: String,
        source: Option<BoxError>,
    },
    /// `CorruptedFileException`.
    #[error("{message}")]
    CorruptedFile {
        message: String,
        source: Option<BoxError>,
    },
    /// `EncryptedDocumentException`.
    #[error("{message}")]
    EncryptedDocument {
        message: String,
        source: Option<BoxError>,
    },
    /// `TikaConfigException`.
    #[error("{message}")]
    Config {
        message: String,
        source: Option<BoxError>,
    },
    /// `MimeTypeException`.
    #[error("{message}")]
    MimeType {
        message: String,
        source: Option<BoxError>,
    },
    /// `TikaMemoryLimitException`.
    #[error("{message}")]
    MemoryLimit { message: String },
    /// `TikaTimeoutException`; `message` already carries the
    /// requested/granted suffix. `-1` millis means unknown.
    #[error("{message}")]
    Timeout {
        message: String,
        requested_millis: i64,
        granted_millis: i64,
    },
    /// `UnsupportedFormatException`.
    #[error("{message}")]
    UnsupportedFormat { message: String },
    /// `ZeroByteFileException`.
    #[error("{message}")]
    ZeroByteFile { message: String },
    /// `EndianUtils.BufferUnderrunException`.
    #[error("Insufficient data left in stream for required read")]
    BufferUnderrun,
    /// `java.io.IOException` (any I/O failure).
    #[error(transparent)]
    Io(std::io::Error),
    /// `FileTooLongException` (an `IOException`).
    #[error("{message}")]
    FileTooLong { message: String },
    /// `org.xml.sax.SAXException`.
    #[error("{message}")]
    Sax {
        message: String,
        source: Option<BoxError>,
    },
    /// `org.xml.sax.SAXParseException`: a well-formedness error from the
    /// XML parser, at a line and column (1-based; no public or system id:
    /// Tika parses streams).
    #[error("{message}")]
    SaxParse {
        line: i32,
        column: i32,
        message: String,
    },
    /// `WriteLimitReachedException` (a `SAXException`).
    #[error(
        "Your document contained more than {write_limit} characters, and so your requested \
         limit has been reached. To receive the full text of the document, increase your \
         limit. (Text up to the limit is however available)."
    )]
    WriteLimitReached { write_limit: i32 },
    /// `EmbeddedLimitReachedException` (unchecked in Java).
    #[error("{}", embedded_limit_message(*limit_type, *limit))]
    EmbeddedLimitReached {
        limit_type: EmbeddedLimitType,
        limit: i64,
    },
    /// `TempLimitReachedException` (unchecked in Java).
    #[error("Temp file limit of {max_bytes} bytes reached; see temp-limits.maxTempBytes")]
    TempLimitReached { max_bytes: i64 },
    /// `org.apache.tika.sax.TaggedSAXException`: a `SAXException` from the
    /// handler tagged `tag` (a `TaggedContentHandler`), wrapping it.
    #[error("{cause}")]
    TaggedSax {
        tag: u64,
        #[source]
        cause: Box<TikaError>,
    },
    /// `org.apache.tika.sax.StoppingEarlyException` (a `SAXException`, used
    /// as its `INSTANCE`): thrown by a handler to stop a SAX parse once it
    /// has what it wants, and caught by the caller. It has no message.
    #[error("")]
    StoppingEarly,
    /// `SecureContentHandler.SecureSAXException`: a suspected zip bomb,
    /// raised by the handler numbered `owner`.
    #[error("{message}")]
    SecureSax { owner: u64, message: String },
    /// A `RuntimeException`: here, a panic caught where Java catches
    /// `RuntimeException` (`CompositeParser`); the message is the panic's.
    /// `class_name` is the Java class: `java.lang.RuntimeException` unless
    /// the panic carried a [`JavaRuntimeException`].
    #[error("{message}")]
    Runtime {
        class_name: &'static str,
        message: String,
    },
}

/// A panic payload (`std::panic::panic_any`) standing for a thrown Java
/// unchecked exception of a given class, such as
/// `java.lang.NullPointerException`; caught as [`TikaError::Runtime`] with
/// that class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JavaRuntimeException {
    pub class_name: &'static str,
    pub message: String,
}

impl TikaError {
    /// `new RuntimeException(message)`.
    pub fn runtime(message: impl Into<String>) -> Self {
        TikaError::Runtime {
            class_name: "java.lang.RuntimeException",
            message: message.into(),
        }
    }

    /// The error a caught panic stands for: a [`JavaRuntimeException`]
    /// payload keeps its class, a string payload is a
    /// `java.lang.RuntimeException` with that message.
    pub fn from_panic(payload: &(dyn std::any::Any + Send)) -> Self {
        if let Some(j) = payload.downcast_ref::<JavaRuntimeException>() {
            return TikaError::Runtime {
                class_name: j.class_name,
                message: j.message.clone(),
            };
        }
        let message = payload
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_default();
        TikaError::runtime(message)
    }
}

impl TikaError {
    /// `new TikaException(msg)`.
    pub fn tika(message: impl Into<String>) -> Self {
        TikaError::Tika {
            message: message.into(),
            source: None,
        }
    }

    /// `new AccessPermissionException()`; use [`with_source`](Self::with_source)
    /// for the cause overloads.
    pub fn access_permission() -> Self {
        Self::access_permission_msg(ACCESS_PERMISSION_MESSAGE)
    }

    /// `new AccessPermissionException(info)`.
    pub fn access_permission_msg(info: impl Into<String>) -> Self {
        TikaError::AccessPermission {
            message: info.into(),
            source: None,
        }
    }

    /// `new CorruptedFileException(msg)`.
    pub fn corrupted_file(message: impl Into<String>) -> Self {
        TikaError::CorruptedFile {
            message: message.into(),
            source: None,
        }
    }

    /// `new EncryptedDocumentException()`.
    pub fn encrypted_document() -> Self {
        Self::encrypted_document_msg(ENCRYPTED_MESSAGE)
    }

    /// `new EncryptedDocumentException(info)`.
    pub fn encrypted_document_msg(info: impl Into<String>) -> Self {
        TikaError::EncryptedDocument {
            message: info.into(),
            source: None,
        }
    }

    /// `new MimeTypeException(msg)`.
    pub fn mime_type(message: impl Into<String>) -> Self {
        TikaError::MimeType {
            message: message.into(),
            source: None,
        }
    }

    /// `new TikaConfigException(msg)`.
    pub fn config(message: impl Into<String>) -> Self {
        TikaError::Config {
            message: message.into(),
            source: None,
        }
    }

    /// `new TikaMemoryLimitException(msg)`.
    pub fn memory_limit(message: impl Into<String>) -> Self {
        TikaError::MemoryLimit {
            message: message.into(),
        }
    }

    /// `new TikaMemoryLimitException(triedToAllocate, maxAllowable)`.
    pub fn memory_limit_exceeded(tried_to_allocate: i64, max_allowable: i64) -> Self {
        Self::memory_limit(format!(
            "Tried to allocate {tried_to_allocate} bytes, but {max_allowable} is the maximum \
             allowed. Please open an issue https://issues.apache.org/jira/projects/TIKA if you \
             believe this file is not corrupt."
        ))
    }

    /// `new TikaTimeoutException(message)`: requested/granted unknown.
    pub fn timeout(message: impl Into<String>) -> Self {
        Self::timeout_with(message, UNKNOWN_MILLIS, UNKNOWN_MILLIS)
    }

    /// `new TikaTimeoutException(message, requestedMillis, grantedMillis)`.
    pub fn timeout_with(
        message: impl Into<String>,
        requested_millis: i64,
        granted_millis: i64,
    ) -> Self {
        let message = message.into();
        let message = if requested_millis == UNKNOWN_MILLIS || granted_millis == UNKNOWN_MILLIS {
            message
        } else {
            let clipped_by = if granted_millis < requested_millis {
                " (task remaining)"
            } else {
                " -- budget exhausted"
            };
            format!(
                "{message}: requested={requested_millis}ms, granted={granted_millis}ms{clipped_by}"
            )
        };
        TikaError::Timeout {
            message,
            requested_millis,
            granted_millis,
        }
    }

    /// `new UnsupportedFormatException(msg)`.
    pub fn unsupported_format(message: impl Into<String>) -> Self {
        TikaError::UnsupportedFormat {
            message: message.into(),
        }
    }

    /// `new ZeroByteFileException(msg)`.
    pub fn zero_byte_file(message: impl Into<String>) -> Self {
        TikaError::ZeroByteFile {
            message: message.into(),
        }
    }

    /// `new EndianUtils.BufferUnderrunException()`.
    pub fn buffer_underrun() -> Self {
        TikaError::BufferUnderrun
    }

    /// `new FileTooLongException(msg)`.
    pub fn file_too_long(message: impl Into<String>) -> Self {
        TikaError::FileTooLong {
            message: message.into(),
        }
    }

    /// `new FileTooLongException(length, maxLength)`.
    pub fn file_too_long_by(length: i64, max_length: i64) -> Self {
        Self::file_too_long(format!(
            "File is {length} bytes, but {max_length} is the maximum length allowed.  You can \
             modify maxLength via the setter on the fetcher."
        ))
    }

    /// `new SAXException(msg)`.
    pub fn sax(message: impl Into<String>) -> Self {
        TikaError::Sax {
            message: message.into(),
            source: None,
        }
    }

    /// `new WriteLimitReachedException(writeLimit)`.
    pub fn write_limit_reached(write_limit: i32) -> Self {
        TikaError::WriteLimitReached { write_limit }
    }

    /// `new EmbeddedLimitReachedException(limitType, limit)`.
    pub fn embedded_limit_reached(limit_type: EmbeddedLimitType, limit: i64) -> Self {
        TikaError::EmbeddedLimitReached { limit_type, limit }
    }

    /// `new TempLimitReachedException(maxBytes)`.
    pub fn temp_limit_reached(max_bytes: i64) -> Self {
        TikaError::TempLimitReached { max_bytes }
    }

    /// Carry this error through an `io::Read`/`io::Write` boundary (Java
    /// throws Tika's unchecked exceptions straight through stream calls).
    /// `From<io::Error>` unwraps it again, so `?` restores the variant.
    pub fn into_io_error(self) -> std::io::Error {
        match self {
            TikaError::Io(e) => e,
            other => std::io::Error::other(other),
        }
    }

    /// The `TikaError` carried by `e` (see [`into_io_error`](Self::into_io_error)).
    pub fn carried_by(e: &std::io::Error) -> Option<&TikaError> {
        e.get_ref().and_then(|r| r.downcast_ref::<TikaError>())
    }

    /// Attach a cause (the Java `(..., Throwable cause)` constructors). Only
    /// the kinds whose Java class takes a cause accept one; on the others
    /// this panics, as there is no such Java constructor.
    pub fn with_source(mut self, cause: impl Into<BoxError>) -> Self {
        match &mut self {
            TikaError::Tika { source, .. }
            | TikaError::AccessPermission { source, .. }
            | TikaError::CorruptedFile { source, .. }
            | TikaError::EncryptedDocument { source, .. }
            | TikaError::Config { source, .. }
            | TikaError::MimeType { source, .. }
            | TikaError::Sax { source, .. } => *source = Some(cause.into()),
            other => panic!("{} takes no cause", other.java_class_name()),
        }
        self
    }

    /// The Java class this error stands for, as printed in stack traces.
    pub fn java_class_name(&self) -> &'static str {
        match self {
            TikaError::Tika { .. } => "org.apache.tika.exception.TikaException",
            TikaError::AccessPermission { .. } => {
                "org.apache.tika.exception.AccessPermissionException"
            }
            TikaError::CorruptedFile { .. } => "org.apache.tika.exception.CorruptedFileException",
            TikaError::EncryptedDocument { .. } => {
                "org.apache.tika.exception.EncryptedDocumentException"
            }
            TikaError::Config { .. } => "org.apache.tika.exception.TikaConfigException",
            TikaError::MimeType { .. } => "org.apache.tika.mime.MimeTypeException",
            TikaError::MemoryLimit { .. } => "org.apache.tika.exception.TikaMemoryLimitException",
            TikaError::Timeout { .. } => "org.apache.tika.exception.TikaTimeoutException",
            TikaError::UnsupportedFormat { .. } => {
                "org.apache.tika.exception.UnsupportedFormatException"
            }
            TikaError::ZeroByteFile { .. } => "org.apache.tika.exception.ZeroByteFileException",
            TikaError::BufferUnderrun => "org.apache.tika.io.EndianUtils$BufferUnderrunException",
            TikaError::Io(e) => e
                .get_ref()
                .and_then(|inner| inner.downcast_ref::<JavaIoException>())
                .map_or("java.io.IOException", |j| j.class_name),
            TikaError::FileTooLong { .. } => "org.apache.tika.exception.FileTooLongException",
            TikaError::Sax { .. } => "org.xml.sax.SAXException",
            TikaError::SaxParse { .. } => "org.xml.sax.SAXParseException",
            TikaError::WriteLimitReached { .. } => {
                "org.apache.tika.exception.WriteLimitReachedException"
            }
            TikaError::EmbeddedLimitReached { .. } => {
                "org.apache.tika.exception.EmbeddedLimitReachedException"
            }
            TikaError::TempLimitReached { .. } => {
                "org.apache.tika.exception.TempLimitReachedException"
            }
            TikaError::TaggedSax { .. } => "org.apache.tika.sax.TaggedSAXException",
            TikaError::SecureSax { .. } => {
                "org.apache.tika.sax.SecureContentHandler$SecureSAXException"
            }
            TikaError::StoppingEarly => "org.apache.tika.sax.StoppingEarlyException",
            TikaError::Runtime { class_name, .. } => class_name,
        }
    }

    /// Java `Throwable.toString()`: `<class name>: <message>` (the first
    /// line of a stack trace).
    pub fn java_to_string(&self) -> String {
        if matches!(self, TikaError::StoppingEarly) {
            // a null message: the class name alone
            return self.java_class_name().to_string();
        }
        if let TikaError::SaxParse {
            line,
            column,
            message,
        } = self
        {
            // SAXParseException.toString()
            return format!(
                "org.xml.sax.SAXParseException; lineNumber: {line}; columnNumber: {column}; \
                 {message}"
            );
        }
        format!("{}: {self}", self.java_class_name())
    }

    /// `instanceof TikaException`.
    pub fn is_tika_exception(&self) -> bool {
        matches!(
            self,
            TikaError::Tika { .. }
                | TikaError::AccessPermission { .. }
                | TikaError::CorruptedFile { .. }
                | TikaError::EncryptedDocument { .. }
                | TikaError::Config { .. }
                | TikaError::MimeType { .. }
                | TikaError::MemoryLimit { .. }
                | TikaError::Timeout { .. }
                | TikaError::UnsupportedFormat { .. }
                | TikaError::ZeroByteFile { .. }
                | TikaError::BufferUnderrun
        )
    }

    /// `instanceof IOException`.
    pub fn is_io_exception(&self) -> bool {
        matches!(self, TikaError::Io(_) | TikaError::FileTooLong { .. })
    }

    /// `instanceof SAXException`.
    pub fn is_sax_exception(&self) -> bool {
        matches!(
            self,
            TikaError::Sax { .. }
                | TikaError::SaxParse { .. }
                | TikaError::WriteLimitReached { .. }
                | TikaError::TaggedSax { .. }
                | TikaError::SecureSax { .. }
                | TikaError::StoppingEarly
        )
    }

    /// `instanceof RuntimeException` (unchecked in Java).
    pub fn is_runtime_exception(&self) -> bool {
        matches!(
            self,
            TikaError::EmbeddedLimitReached { .. }
                | TikaError::TempLimitReached { .. }
                | TikaError::Runtime { .. }
        )
    }

    /// `TikaTimeoutException.isClippedByRemaining()`; `false` for other kinds.
    pub fn is_clipped_by_remaining(&self) -> bool {
        match self {
            TikaError::Timeout {
                requested_millis,
                granted_millis,
                ..
            } => {
                *requested_millis != UNKNOWN_MILLIS
                    && *granted_millis != UNKNOWN_MILLIS
                    && granted_millis < requested_millis
            }
            _ => false,
        }
    }
}

/// The write limit of the first `WriteLimitReached` in `err`'s cause chain
/// (at most 100 links deep, as in Java).
fn find_write_limit(err: &(dyn Error + 'static)) -> Option<i32> {
    let mut cur: Option<&(dyn Error + 'static)> = Some(err);
    let mut depth = 0;
    while let Some(e) = cur {
        if depth > MAX_CAUSE_DEPTH {
            return None;
        }
        if let Some(TikaError::WriteLimitReached { write_limit }) = e.downcast_ref::<TikaError>() {
            return Some(*write_limit);
        }
        cur = e.source();
        depth += 1;
    }
    None
}

/// `WriteLimitReachedException.isWriteLimitReached(t)`: is a write-limit
/// error anywhere in the cause chain?
pub fn is_write_limit_reached(err: &(dyn Error + 'static)) -> bool {
    find_write_limit(err).is_some()
}

/// `WriteLimitReachedException.throwIfWriteLimitReached(ex)`: `Err` with
/// the write-limit error found in the cause chain (Java rethrows that same
/// object; it carries only the limit, so an equal one is returned).
pub fn throw_if_write_limit_reached(err: &(dyn Error + 'static)) -> Result<()> {
    match find_write_limit(err) {
        Some(limit) => Err(TikaError::write_limit_reached(limit)),
        None => Ok(()),
    }
}

/// `ZeroByteFileException.IgnoreZeroByteFileException`: when present in the
/// parse context, auto-detection and the recursive wrapper skip zero-byte
/// files instead of failing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IgnoreZeroByteFile;

/// Unwraps a `TikaError` carried inside the `io::Error`
/// ([`TikaError::into_io_error`]); any other I/O failure is `Io`.
impl From<std::io::Error> for TikaError {
    fn from(e: std::io::Error) -> Self {
        if TikaError::carried_by(&e).is_some() {
            if let Some(inner) = e.into_inner()
                && let Ok(t) = inner.downcast::<TikaError>()
            {
                return *t;
            }
            unreachable!("checked above");
        }
        TikaError::Io(e)
    }
}
