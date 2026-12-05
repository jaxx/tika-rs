// SPDX-License-Identifier: Apache-2.0

//! `java.util.zip.Inflater` (raw deflate, `nowrap = true`) over flate2, and
//! `InflaterInputStream`'s read loop.

use std::io::{self, Read};

use flate2::{Decompress, FlushDecompress, Status};

/// `new Inflater(nowrap)`.
pub(crate) struct Inflater {
    d: Decompress,
    zlib_header: bool,
    input: Vec<u8>,
    pos: usize,
    finished: bool,
}

/// `DataFormatException`: the deflate data is invalid.
pub(crate) struct DataFormatException(pub String);

impl Inflater {
    /// `new Inflater(true)`: raw deflate.
    pub(crate) fn new() -> Self {
        Self::with_zlib_header(false)
    }

    /// `new Inflater(!zlibHeader)`.
    pub(crate) fn with_zlib_header(zlib_header: bool) -> Self {
        Inflater {
            d: Decompress::new(zlib_header),
            zlib_header,
            input: Vec::new(),
            pos: 0,
            finished: false,
        }
    }

    /// `setInput(b, off, len)`.
    pub(crate) fn set_input(&mut self, b: &[u8]) {
        self.input.clear();
        self.input.extend_from_slice(b);
        self.pos = 0;
    }

    /// `needsInput()`: the input given is used up.
    pub(crate) fn needs_input(&self) -> bool {
        self.pos >= self.input.len()
    }

    /// `finished()`: the end of the deflate stream was reached.
    pub(crate) fn finished(&self) -> bool {
        self.finished
    }

    /// `needsDictionary()`: raw deflate has no preset dictionary.
    pub(crate) fn needs_dictionary(&self) -> bool {
        false
    }

    /// `getRemaining()`: the input given but not used yet.
    pub(crate) fn get_remaining(&self) -> usize {
        self.input.len() - self.pos
    }

    /// `getBytesRead()`: the compressed bytes consumed so far.
    pub(crate) fn get_bytes_read(&self) -> u64 {
        self.d.total_in()
    }

    /// `inflate(b, off, len)`: the bytes written to `out` (0 when more
    /// input is needed or the stream has ended).
    pub(crate) fn inflate(&mut self, out: &mut [u8]) -> Result<usize, DataFormatException> {
        if self.finished || out.is_empty() {
            return Ok(0);
        }
        let in_before = self.d.total_in();
        let out_before = self.d.total_out();
        let status = self
            .d
            .decompress(&self.input[self.pos..], out, FlushDecompress::None)
            .map_err(|e| DataFormatException(e.to_string()))?;
        self.pos += (self.d.total_in() - in_before) as usize;
        if status == Status::StreamEnd {
            self.finished = true;
        }
        Ok((self.d.total_out() - out_before) as usize)
    }

    /// `reset()`.
    pub(crate) fn reset(&mut self) {
        self.d.reset(self.zlib_header);
        self.input.clear();
        self.pos = 0;
        self.finished = false;
    }
}

/// `new InflaterInputStream(in, new Inflater(true))` (512-byte input
/// buffer): the end of `inner` before the end of the deflate stream is
/// "Unexpected end of ZLIB input stream", bad data a `ZipException`.
pub(crate) struct InflaterInputStream<R: Read> {
    inner: R,
    inf: Inflater,
    buf: Box<[u8; 512]>,
    reach_eof: bool,
}

impl<R: Read> InflaterInputStream<R> {
    pub(crate) fn new(inner: R) -> Self {
        Self::with_inflater(inner, Inflater::new())
    }

    /// `new InflaterInputStream(in, inflater)`.
    pub(crate) fn with_inflater(inner: R, inf: Inflater) -> Self {
        InflaterInputStream {
            inner,
            inf,
            buf: Box::new([0u8; 512]),
            reach_eof: false,
        }
    }
}

impl<R: Read> Read for InflaterInputStream<R> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        if b.is_empty() || self.reach_eof {
            return Ok(0);
        }
        loop {
            let n = self.inf.inflate(b).map_err(|e| super::zip_exception(e.0))?;
            if n > 0 {
                return Ok(n);
            }
            if self.inf.finished() || self.inf.needs_dictionary() {
                self.reach_eof = true;
                return Ok(0);
            }
            if self.inf.needs_input() {
                // fill()
                let len = self.inner.read(&mut self.buf[..])?;
                if len == 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "Unexpected end of ZLIB input stream",
                    ));
                }
                self.inf.set_input(&self.buf[..len]);
            }
        }
    }
}
