// SPDX-License-Identifier: Apache-2.0

//! `org.apache.commons.compress.compressors`: `CompressorStreamFactory.detect`.

use std::io::{self, Read};

/// `CompressorStreamFactory` names.
pub mod names {
    pub const BROTLI: &str = "br";
    pub const BZIP2: &str = "bzip2";
    pub const GZIP: &str = "gz";
    pub const PACK200: &str = "pack200";
    pub const XZ: &str = "xz";
    pub const LZMA: &str = "lzma";
    pub const SNAPPY_FRAMED: &str = "snappy-framed";
    pub const SNAPPY_RAW: &str = "snappy-raw";
    pub const Z: &str = "z";
    pub const DEFLATE: &str = "deflate";
    pub const DEFLATE64: &str = "deflate64";
    pub const LZ4_BLOCK: &str = "lz4-block";
    pub const LZ4_FRAMED: &str = "lz4-framed";
    pub const ZSTANDARD: &str = "zstd";
}

/// `CompressorStreamFactory.detect(new ByteArrayInputStream(data))`: the
/// compression format `data` starts with (by its first 12 bytes), or an
/// error ("No Compressor found for the stream signature.").
pub fn detect(data: &[u8]) -> io::Result<&'static str> {
    let mut signature = [0u8; 12];
    let signature_length = data.len().min(signature.len());
    signature[..signature_length].copy_from_slice(&data[..signature_length]);
    let s = &signature;
    let n = signature_length;
    if n >= 3 && s[..3] == *b"BZh" {
        return Ok(names::BZIP2);
    }
    if n >= 2 && s[0] == 31 && s[1] == 0x8b {
        return Ok(names::GZIP);
    }
    if n >= 4 && s[..4] == [0xCA, 0xFE, 0xD0, 0x0D] {
        return Ok(names::PACK200);
    }
    // FramedSnappyCompressorInputStream.SZ_SIGNATURE
    const SZ_SIGNATURE: [u8; 10] = [0xff, 6, 0, 0, b's', b'N', b'a', b'P', b'p', b'Y'];
    if n >= SZ_SIGNATURE.len() && s[..SZ_SIGNATURE.len()] == SZ_SIGNATURE {
        return Ok(names::SNAPPY_FRAMED);
    }
    if n > 3 && s[0] == 0x1f && s[1] == 0x9d {
        return Ok(names::Z);
    }
    if n > 3 && s[0] == 0x78 && matches!(s[1], 0x01 | 0x5e | 0x9c | 0xda) {
        return Ok(names::DEFLATE);
    }
    if n >= 6 && s[..6] == [0xFD, b'7', b'z', b'X', b'Z', 0] {
        return Ok(names::XZ);
    }
    if n >= 3 && s[..3] == [0x5D, 0, 0] {
        return Ok(names::LZMA);
    }
    if n >= 4 && s[..4] == [4, 0x22, 0x4d, 0x18] {
        return Ok(names::LZ4_FRAMED);
    }
    if zstd_matches(s, n) {
        return Ok(names::ZSTANDARD);
    }
    Err(io::Error::other(
        "No Compressor found for the stream signature.",
    ))
}

/// `ZstdUtils.matches`: a frame, or a skippable frame (`0x5?` then
/// `2A 4D 18`).
fn zstd_matches(signature: &[u8; 12], length: usize) -> bool {
    if length < 4 {
        return false;
    }
    if signature[..4] == [0x28, 0xB5, 0x2F, 0xFD] {
        return true;
    }
    signature[0] & 0xF0 == 0x50 && signature[1..4] == [0x2A, 0x4D, 0x18]
}

pub mod gzip;
pub mod z;

/// `org.apache.commons.compress.MemoryLimitException`: decompressing would
/// need more memory than the limit allows. Carried inside an
/// [`io::Error`]; see [`MemoryLimitException::is_cause_of`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryLimitException {
    memory_needed_kib: i64,
    memory_limit_kib: i64,
}

impl MemoryLimitException {
    pub fn new(memory_needed_kib: i64, memory_limit_kib: i64) -> Self {
        MemoryLimitException {
            memory_needed_kib,
            memory_limit_kib,
        }
    }

    /// Whether `e` carries a `MemoryLimitException`.
    pub fn is_cause_of(e: &io::Error) -> bool {
        e.get_ref().is_some_and(|inner| inner.is::<Self>())
    }
}

/// `String.format("%,d", n)` in the root locale.
fn grouped(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

impl std::fmt::Display for MemoryLimitException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} KiB of memory would be needed; limit was {} KiB. If the file is not corrupt, \
             consider increasing the memory limit.",
            grouped(self.memory_needed_kib),
            grouped(self.memory_limit_kib)
        )
    }
}

impl std::error::Error for MemoryLimitException {}

impl From<MemoryLimitException> for io::Error {
    fn from(e: MemoryLimitException) -> Self {
        io::Error::other(e)
    }
}

/// `CompressorException`: a stream could not be made; the cause is the
/// `IOException` its constructor threw, if any.
#[derive(Debug)]
pub struct CompressorException {
    message: String,
    cause: Option<io::Error>,
}

impl CompressorException {
    fn new(message: impl Into<String>, cause: Option<io::Error>) -> Self {
        CompressorException {
            message: message.into(),
            cause,
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    /// `getCause()`.
    pub fn cause(&self) -> Option<&io::Error> {
        self.cause.as_ref()
    }

    /// `getCause() instanceof MemoryLimitException`.
    pub fn is_memory_limit(&self) -> bool {
        self.cause
            .as_ref()
            .is_some_and(MemoryLimitException::is_cause_of)
    }
}

impl std::fmt::Display for CompressorException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CompressorException {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.cause
            .as_ref()
            .map(|e| e as &(dyn std::error::Error + 'static))
    }
}

/// A `CompressorInputStream`: the uncompressed bytes, which stream class
/// made them ([`name`](Self::name)), and a gzip stream's header.
pub struct CompressorInputStream {
    name: &'static str,
    gzip_parameters: Option<gzip::GzipParameters>,
    inner: Box<dyn Read + Send>,
}

impl std::fmt::Debug for CompressorInputStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CompressorInputStream")
            .field("name", &self.name)
            .field("gzip_parameters", &self.gzip_parameters)
            .finish_non_exhaustive()
    }
}

impl CompressorInputStream {
    /// The [`names`] constant of the stream's format (its Java class).
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// `GzipCompressorInputStream.getMetaData()` for a gzip stream: the
    /// first member's header.
    pub fn gzip_meta_data(&self) -> Option<&gzip::GzipParameters> {
        self.gzip_parameters.as_ref()
    }
}

impl Read for CompressorInputStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf)
    }
}

/// The xz library's out-of-memory errors as `MemoryLimitException`s
/// (`XZCompressorInputStream` and `LZMACompressorInputStream` translate
/// `org.tukaani.xz.MemoryLimitException`).
struct XzErrors<R>(R, i32);

impl<R: Read> Read for XzErrors<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf).map_err(|e| {
            if e.kind() == io::ErrorKind::OutOfMemory {
                // the library does not say how much it needed
                MemoryLimitException::new(-1, i64::from(self.1)).into()
            } else {
                e
            }
        })
    }
}

/// `CompressorStreamFactory(decompressUntilEOF, memoryLimitInKb)`: makes
/// the input streams by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompressorStreamFactory {
    decompress_concatenated: bool,
    memory_limit_in_kb: i32,
}

impl Default for CompressorStreamFactory {
    /// `new CompressorStreamFactory()`: no concatenation, no limit.
    fn default() -> Self {
        Self::new(false, -1)
    }
}

impl CompressorStreamFactory {
    pub fn new(decompress_concatenated: bool, memory_limit_in_kb: i32) -> Self {
        CompressorStreamFactory {
            decompress_concatenated,
            memory_limit_in_kb,
        }
    }

    /// `getInputStreamCompressorNames()`: the names a stream can be made
    /// for (Java's list; `pack200`, `deflate64`, `lz4-block` and
    /// `snappy-raw` are not ported, see [`create_compressor_input_stream`]).
    ///
    /// [`create_compressor_input_stream`]: Self::create_compressor_input_stream
    pub fn get_input_stream_compressor_names() -> &'static [&'static str] {
        &[
            names::GZIP,
            names::BROTLI,
            names::BZIP2,
            names::XZ,
            names::LZMA,
            names::PACK200,
            names::DEFLATE,
            names::SNAPPY_RAW,
            names::SNAPPY_FRAMED,
            names::Z,
            names::LZ4_BLOCK,
            names::LZ4_FRAMED,
            names::ZSTANDARD,
            names::DEFLATE64,
        ]
    }

    /// `createCompressorInputStream(name, in)`. A constructor's
    /// `IOException` becomes "Could not create CompressorInputStream."
    /// with it as the cause; an unknown name is "Compressor: <name> not
    /// found.". Not ported (a `CompressorException` whose cause is
    /// `Unsupported`): pack200, deflate64, lz4-block, snappy-raw and
    /// zstd (Tika's app ships without zstd-jni, so Java has no zstd
    /// either).
    pub fn create_compressor_input_stream<R: Read + Send + 'static>(
        &self,
        name: &str,
        input: R,
    ) -> Result<CompressorInputStream, CompressorException> {
        let created = |name: &'static str, inner: Box<dyn Read + Send>| CompressorInputStream {
            name,
            gzip_parameters: None,
            inner,
        };
        let could_not = |e: io::Error| {
            CompressorException::new("Could not create CompressorInputStream.", Some(e))
        };
        let concatenated = self.decompress_concatenated;
        let limit = self.memory_limit_in_kb;
        let lower = name.to_ascii_lowercase();
        match lower.as_str() {
            names::GZIP => {
                let gz =
                    gzip::GzipCompressorInputStream::new(input, concatenated).map_err(could_not)?;
                let parameters = gz.get_meta_data().clone();
                Ok(CompressorInputStream {
                    name: names::GZIP,
                    gzip_parameters: Some(parameters),
                    inner: Box::new(gz),
                })
            }
            names::BZIP2 => Ok(created(
                names::BZIP2,
                if concatenated {
                    Box::new(bzip2::read::MultiBzDecoder::new(input))
                } else {
                    Box::new(bzip2::read::BzDecoder::new(input))
                },
            )),
            names::BROTLI => Ok(created(
                names::BROTLI,
                Box::new(brotli_decompressor::Decompressor::new(input, 4096)),
            )),
            names::XZ => {
                let kib = if limit < 0 { u32::MAX } else { limit as u32 };
                let xz = lzma_rust2::XzReader::new_mem_limit(input, concatenated, kib);
                Ok(created(names::XZ, Box::new(XzErrors(xz, limit))))
            }
            names::LZMA => {
                let lzma = lzma(input, limit).map_err(could_not)?;
                Ok(created(names::LZMA, Box::new(XzErrors(lzma, limit))))
            }
            names::SNAPPY_FRAMED => Ok(created(
                names::SNAPPY_FRAMED,
                Box::new(snap::read::FrameDecoder::new(input)),
            )),
            names::Z => Ok(created(
                names::Z,
                Box::new(z::ZCompressorInputStream::new(input, limit).map_err(could_not)?),
            )),
            names::DEFLATE => Ok(created(
                names::DEFLATE,
                // DeflateCompressorInputStream: zlib header by default
                Box::new(
                    crate::archivers::zip::inflater::InflaterInputStream::with_inflater(
                        input,
                        crate::archivers::zip::inflater::Inflater::with_zlib_header(true),
                    ),
                ),
            )),
            names::LZ4_FRAMED => Ok(created(
                names::LZ4_FRAMED,
                Box::new(lz4_flex::frame::FrameDecoder::new(input)),
            )),
            names::PACK200
            | names::SNAPPY_RAW
            | names::DEFLATE64
            | names::LZ4_BLOCK
            | names::ZSTANDARD => Err(could_not(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("the {lower} compressor is not ported"),
            ))),
            _ => Err(CompressorException::new(
                format!("Compressor: {name} not found."),
                None,
            )),
        }
    }
}

/// `LZMACompressorInputStream(in, memoryLimitKiB)`: the 13-byte header is
/// read now and the dictionary checked against the limit
/// (`LZMAInputStream.getMemoryUsage`).
fn lzma<R: Read>(mut input: R, limit_kib: i32) -> io::Result<lzma_rust2::LzmaReader<R>> {
    let mut header = [0u8; 13];
    if crate::utils::read_fully(&mut input, &mut header)? != header.len() {
        return Err(crate::utils::eof());
    }
    let props = header[0];
    let dict_size = u32::from_le_bytes([header[1], header[2], header[3], header[4]]);
    let mut uncomp = [0u8; 8];
    uncomp.copy_from_slice(&header[5..13]);
    let uncomp_size = u64::from_le_bytes(uncomp);
    if dict_size > i32::MAX as u32 {
        // getDictSize: negative as a Java int
        return Err(io::Error::other(
            "LZMA dictionary is too big for this implementation",
        ));
    }
    let needed = lzma_rust2::lzma_get_memory_usage_by_props(dict_size, props)?;
    if limit_kib > -1 && i64::from(needed) > i64::from(limit_kib) {
        return Err(MemoryLimitException::new(i64::from(needed), i64::from(limit_kib)).into());
    }
    lzma_rust2::LzmaReader::new_with_props(input, uncomp_size, props, dict_size, None)
}
