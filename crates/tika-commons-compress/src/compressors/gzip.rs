// SPDX-License-Identifier: Apache-2.0

//! `org.apache.commons.compress.compressors.gzip`: `GzipCompressorInputStream`
//! (RFC 1952 members over `new Inflater(true)`), `GzipParameters` (what the
//! header says) and `GzipUtils.getUncompressedFileName`.

use std::io::{self, Read};

use crate::archivers::zip::inflater::Inflater;

const ID1: u8 = 31;
const ID2: u8 = 0x8b;
const FHCRC: u8 = 0x02;
const FEXTRA: u8 = 0x04;
const FNAME: u8 = 0x08;
const FCOMMENT: u8 = 0x10;
const FRESERVED: u8 = 0xE0;
const DEFLATED: u8 = 8;

/// `GzipParameters`: the header fields of the member being read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GzipParameters {
    /// MTIME, seconds since the epoch (0: none).
    modification_time: i64,
    file_name: Option<String>,
    comment: Option<String>,
    operating_system: u8,
    extra_field: Option<Vec<u8>>,
    header_crc: bool,
}

impl GzipParameters {
    /// `getModificationInstant().getEpochSecond()`.
    pub fn modification_time(&self) -> i64 {
        self.modification_time
    }

    /// `getFileName()`: FNAME, ISO-8859-1.
    pub fn file_name(&self) -> Option<&str> {
        self.file_name.as_deref()
    }

    /// `getComment()`: FCOMMENT, ISO-8859-1.
    pub fn comment(&self) -> Option<&str> {
        self.comment.as_deref()
    }

    /// `getOperatingSystem()`.
    pub fn operating_system(&self) -> u8 {
        self.operating_system
    }

    /// The FEXTRA bytes (Java parses them into an `ExtraField`).
    pub fn extra_field(&self) -> Option<&[u8]> {
        self.extra_field.as_deref()
    }

    /// `getHeaderCRC()`: FHCRC was set.
    pub fn header_crc(&self) -> bool {
        self.header_crc
    }
}

/// A `BufferedInputStream`-like reader with the one mark the stream needs:
/// after a member's deflate data ends, the bytes the inflater did not use
/// are read again as the trailer.
struct Input<R> {
    inner: R,
    pending: Vec<u8>,
    pos: usize,
}

impl<R: Read> Input<R> {
    fn read_byte(&mut self) -> io::Result<Option<u8>> {
        let mut b = [0u8; 1];
        Ok(match self.read(&mut b)? {
            0 => None,
            _ => Some(b[0]),
        })
    }

    /// `DataInput.readUnsignedByte`: EOF is an `EOFException`.
    fn read_unsigned_byte(&mut self) -> io::Result<u8> {
        self.read_byte()?.ok_or_else(crate::utils::eof)
    }

    fn read_fully(&mut self, buf: &mut [u8]) -> io::Result<()> {
        if crate::utils::read_fully(self, buf)? != buf.len() {
            return Err(crate::utils::eof());
        }
        Ok(())
    }

    /// `ByteUtils.fromLittleEndian(inData, n)`.
    fn read_le(&mut self, n: usize) -> io::Result<i64> {
        let mut v: i64 = 0;
        for i in 0..n {
            v |= i64::from(self.read_unsigned_byte()?) << (8 * i);
        }
        Ok(v)
    }

    /// Put back bytes read from the buffer but not used.
    fn unread(&mut self, bytes: &[u8]) {
        let mut rest = bytes.to_vec();
        rest.extend_from_slice(&self.pending[self.pos..]);
        self.pending = rest;
        self.pos = 0;
    }
}

impl<R: Read> Read for Input<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos < self.pending.len() {
            let n = buf.len().min(self.pending.len() - self.pos);
            buf[..n].copy_from_slice(&self.pending[self.pos..self.pos + n]);
            self.pos += n;
            if self.pos == self.pending.len() {
                self.pending.clear();
                self.pos = 0;
            }
            return Ok(n);
        }
        self.inner.read(buf)
    }
}

/// `GzipCompressorInputStream`: the header is read when the stream is
/// made; the data is checked against the trailer's CRC32 and size.
pub struct GzipCompressorInputStream<R: Read> {
    input: Input<R>,
    buf: Box<[u8; 8192]>,
    buf_used: usize,
    inflater: Option<Inflater>,
    crc: flate2::Crc,
    bytes_written: u64,
    decompress_concatenated: bool,
    end_reached: bool,
    parameters: GzipParameters,
}

impl<R: Read> std::fmt::Debug for GzipCompressorInputStream<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GzipCompressorInputStream")
            .field("parameters", &self.parameters)
            .finish_non_exhaustive()
    }
}

impl<R: Read> GzipCompressorInputStream<R> {
    /// `GzipCompressorInputStream.builder().setInputStream(in)
    /// .setDecompressConcatenated(..).get()`: reads the first header.
    pub fn new(inner: R, decompress_concatenated: bool) -> io::Result<Self> {
        let mut s = GzipCompressorInputStream {
            input: Input {
                inner,
                pending: Vec::new(),
                pos: 0,
            },
            buf: Box::new([0u8; 8192]),
            buf_used: 0,
            inflater: Some(Inflater::new()),
            crc: flate2::Crc::new(),
            bytes_written: 0,
            decompress_concatenated,
            end_reached: false,
            parameters: GzipParameters::default(),
        };
        s.init(true)?;
        Ok(s)
    }

    /// `getMetaData()`: the current member's header.
    pub fn get_meta_data(&self) -> &GzipParameters {
        &self.parameters
    }

    /// `init(isFirstMember)`: `false` at the end of the input after a
    /// member.
    fn init(&mut self, is_first_member: bool) -> io::Result<bool> {
        let magic0 = self.input.read_byte()?;
        if magic0.is_none() && !is_first_member {
            return Ok(false);
        }
        if magic0 != Some(ID1) || self.input.read_byte()? != Some(ID2) {
            return Err(io::Error::other(if is_first_member {
                "Input is not in the .gz format."
            } else {
                "Unexpected data after a valid .gz stream."
            }));
        }
        let mut parameters = GzipParameters::default();
        let method = self.input.read_unsigned_byte()?;
        if method != DEFLATED {
            return Err(io::Error::other(format!(
                "Unsupported compression method {method} in the .gz header"
            )));
        }
        let flg = self.input.read_unsigned_byte()?;
        if flg & FRESERVED != 0 {
            return Err(io::Error::other(
                "Reserved flags are set in the .gz header.",
            ));
        }
        parameters.modification_time = self.input.read_le(4)?;
        // extra flags: the compression level, not kept here
        self.input.read_unsigned_byte()?;
        parameters.operating_system = self.input.read_unsigned_byte()?;
        if flg & FEXTRA != 0 {
            let mut xlen = usize::from(self.input.read_unsigned_byte()?);
            xlen |= usize::from(self.input.read_unsigned_byte()?) << 8;
            let mut extra = vec![0u8; xlen];
            self.input.read_fully(&mut extra)?;
            parameters.extra_field = Some(extra);
        }
        if flg & FNAME != 0 {
            parameters.file_name = Some(latin1(&self.read_to_null()?));
        }
        if flg & FCOMMENT != 0 {
            parameters.comment = Some(latin1(&self.read_to_null()?));
        }
        if flg & FHCRC != 0 {
            parameters.header_crc = true;
            self.input.read_le(2)?;
        }
        self.parameters = parameters;
        if let Some(inflater) = &mut self.inflater {
            inflater.reset();
        }
        self.bytes_written = 0;
        self.crc = flate2::Crc::new();
        Ok(true)
    }

    fn read_to_null(&mut self) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        loop {
            match self.input.read_unsigned_byte()? {
                0 => return Ok(out),
                b => out.push(b),
            }
        }
    }
}

fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

impl<R: Read> Read for GzipCompressorInputStream<R> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        if b.is_empty() {
            return Ok(0);
        }
        if self.end_reached {
            return Ok(0);
        }
        let mut off = 0;
        let mut size = 0;
        while off < b.len() {
            let inflater = self.inflater.as_mut().expect("open until the end");
            // zlib leaves no decoded output behind once its input is used
            // up; miniz may, so drain it before asking for more input (a
            // truncated stream then still gives all that precedes its end)
            let corrupt = |_| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Gzip-compressed data is corrupt.",
                )
            };
            let mut ret = 0;
            if inflater.needs_input() {
                ret = inflater.inflate(&mut b[off..]).map_err(corrupt)?;
            }
            if ret == 0 && !inflater.finished() {
                if inflater.needs_input() {
                    // in.mark(buf.length); bufUsed = in.read(buf)
                    self.buf_used = self.input.read(&mut self.buf[..])?;
                    if self.buf_used == 0 {
                        return Err(crate::utils::eof());
                    }
                    inflater.set_input(&self.buf[..self.buf_used]);
                }
                ret = inflater.inflate(&mut b[off..]).map_err(corrupt)?;
            }
            self.crc.update(&b[off..off + ret]);
            self.bytes_written += ret as u64;
            off += ret;
            size += ret;
            if inflater.finished() {
                // in.reset(); skip what the inflater used
                let remaining = inflater.get_remaining();
                let unused = self.buf[self.buf_used - remaining..self.buf_used].to_vec();
                self.input.unread(&unused);
                self.buf_used = 0;
                let trailer_crc = self.input.read_le(4)?;
                if trailer_crc != i64::from(self.crc.sum()) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "Gzip-compressed data is corrupt (CRC32 error).",
                    ));
                }
                let i_size = self.input.read_le(4)?;
                if i_size != (self.bytes_written & 0xffff_ffff) as i64 {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "Gzip-compressed data is corrupt (uncompressed size mismatch).",
                    ));
                }
                if !self.decompress_concatenated || !self.init(false)? {
                    self.inflater = None;
                    self.end_reached = true;
                    return Ok(size);
                }
            }
        }
        Ok(size)
    }
}

/// `GzipUtils.getUncompressedFileName(fileName)`: the shortest known
/// compressed suffix (case-insensitive) replaced by its uncompressed form,
/// else the name unchanged.
pub fn get_uncompressed_file_name(file_name: &str) -> String {
    const SUFFIXES: [(&str, &str); 11] = [
        (".tgz", ".tar"),
        (".taz", ".tar"),
        (".svgz", ".svg"),
        (".cpgz", ".cpio"),
        (".wmz", ".wmf"),
        (".emz", ".emf"),
        (".gz", ""),
        (".z", ""),
        ("-gz", ""),
        ("-z", ""),
        ("_z", ""),
    ];
    let lower: Vec<char> = file_name.to_lowercase().chars().collect();
    let chars: Vec<char> = file_name.chars().collect();
    let n = lower.len();
    // shortestCompressedSuffix..=longestCompressedSuffix, and i < n
    for i in 2..=5 {
        if i >= n {
            break;
        }
        let tail: String = lower[n - i..].iter().collect();
        if let Some((_, to)) = SUFFIXES.iter().find(|(from, _)| *from == tail) {
            let head: String = chars[..n.min(chars.len()) - i].iter().collect();
            return format!("{head}{to}");
        }
    }
    file_name.to_string()
}
