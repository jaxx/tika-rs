// SPDX-License-Identifier: Apache-2.0

//! `org.apache.commons.compress.compressors`: `CompressorStreamFactory.detect`.

use std::io;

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
