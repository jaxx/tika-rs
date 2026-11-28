// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.enricher.ImageProbe`.

use std::any::Any;
use std::collections::HashMap;
use std::io;

use crate::io::TikaInputStream;
use crate::java::io::InputStream;
use crate::metadata::{Metadata, tiff};

/// The bytes read so far for [`ImageProbe::bytes`].
enum Bytes {
    Unread,
    /// Over the limit or unreadable: Java's `null`.
    None,
    /// The header is the whole image (Java returns the same array).
    Header,
    Read(Vec<u8>),
}

/// `ImageProbe`: what the checks of one image share: its bytes, read once
/// and left in the stream for the engine, the dimensions its parser
/// recorded, and values a check [memoizes](Self::memo).
pub struct ImageProbe<'a> {
    tis: &'a mut TikaInputStream,
    metadata: &'a Metadata,
    memo: HashMap<String, Box<dyn Any + Send>>,
    bytes: Bytes,
    header: Option<Vec<u8>>,
    header_complete: bool,
}

impl<'a> ImageProbe<'a> {
    /// `MAX_BYTES`: images longer than this are not read for a check; the
    /// checks then admit them.
    pub const MAX_BYTES: usize = 64 * 1024 * 1024;

    /// `HEADER_BYTES`: how much of the start [`header`](Self::header)
    /// reads.
    pub const HEADER_BYTES: usize = 1024 * 1024;

    pub fn new(tis: &'a mut TikaInputStream, metadata: &'a Metadata) -> Self {
        ImageProbe {
            tis,
            metadata,
            memo: HashMap::new(),
            bytes: Bytes::Unread,
            header: None,
            header_complete: false,
        }
    }

    /// `recordedWidth()`: `tiff:ImageWidth`.
    pub fn recorded_width(&self) -> Option<i32> {
        self.metadata.get_int(&tiff::IMAGE_WIDTH)
    }

    /// `recordedHeight()`: `tiff:ImageLength`.
    pub fn recorded_height(&self) -> Option<i32> {
        self.metadata.get_int(&tiff::IMAGE_LENGTH)
    }

    /// `length()`: the length without reading, or -1 when the stream does
    /// not know it or knows only a declared length.
    pub fn length(&mut self) -> io::Result<i64> {
        if self.tis.has_reliable_length() {
            self.tis.get_length()
        } else {
            Ok(-1)
        }
    }

    /// `header()`: the first [`HEADER_BYTES`](Self::HEADER_BYTES) (all of
    /// a shorter image), read on first use and left in the stream.
    pub fn header(&mut self) -> io::Result<&[u8]> {
        if self.header.is_none() {
            self.tis.mark(Self::HEADER_BYTES + 1);
            let read = self.tis.read_n_bytes(Self::HEADER_BYTES);
            // finally
            self.tis.reset()?;
            let read = read?;
            self.header_complete = read.len() < Self::HEADER_BYTES;
            self.header = Some(read);
        }
        Ok(self.header.as_deref().unwrap_or_default())
    }

    /// `headerIsComplete()`: whether [`header`](Self::header) is the whole
    /// image.
    pub fn header_is_complete(&mut self) -> io::Result<bool> {
        self.header()?;
        Ok(self.header_complete)
    }

    /// `bytes()`: the whole image, read on first use and left in the
    /// stream; `None` when it is longer than
    /// [`MAX_BYTES`](Self::MAX_BYTES).
    pub fn bytes(&mut self) -> io::Result<Option<&[u8]>> {
        if matches!(self.bytes, Bytes::Unread) {
            // Java marks it read before reading: a failure is not retried
            self.bytes = Bytes::None;
            self.bytes = self.read_bytes()?;
        }
        Ok(match &self.bytes {
            Bytes::Header => self.header.as_deref(),
            Bytes::Read(b) => Some(b),
            Bytes::Unread | Bytes::None => None,
        })
    }

    fn read_bytes(&mut self) -> io::Result<Bytes> {
        if self.length()? > Self::MAX_BYTES as i64 {
            return Ok(Bytes::None);
        }
        if self.header_is_complete()? {
            return Ok(Bytes::Header);
        }
        self.tis.mark(Self::MAX_BYTES + 1);
        let read = self.tis.read_n_bytes(Self::MAX_BYTES + 1);
        self.tis.reset()?;
        let read = read?;
        Ok(if read.len() > Self::MAX_BYTES {
            Bytes::None
        } else {
            Bytes::Read(read)
        })
    }

    /// `memo(key, computation)`: a value one check computes and the next
    /// reuses; computed once per key (a failed computation is not kept).
    /// Asking for a key under another type panics (Java's
    /// `ClassCastException`).
    pub fn memo<T: Any + Send + Clone>(
        &mut self,
        key: &str,
        computation: impl FnOnce() -> io::Result<T>,
    ) -> io::Result<T> {
        if !self.memo.contains_key(key) {
            let value = computation()?;
            self.memo.insert(key.to_string(), Box::new(value));
        }
        Ok(self.memo[key]
            .downcast_ref::<T>()
            .unwrap_or_else(|| panic!("memo {key:?} holds another type"))
            .clone())
    }
}
