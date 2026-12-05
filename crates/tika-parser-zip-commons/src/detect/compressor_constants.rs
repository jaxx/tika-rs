// SPDX-License-Identifier: Apache-2.0

//! `CompressorConstants`.

use tika_commons_compress::compressors::names;
use tika_core::mime::{MediaType, OCTET_STREAM};

use super::application;

/// `CompressorConstants`: the media types of the compression formats
/// commons-compress detects.
#[derive(Debug)]
pub struct CompressorConstants;

impl CompressorConstants {
    /// `getMediaType(name)`: the type of a `CompressorStreamFactory` name,
    /// octet-stream for any other.
    pub fn get_media_type(name: &str) -> MediaType {
        let subtype = match name {
            names::BROTLI => "x-brotli",
            names::LZ4_BLOCK => "x-lz4-block",
            names::LZ4_FRAMED => "x-lz4",
            names::BZIP2 => "x-bzip2",
            names::GZIP => "gzip",
            names::XZ => "x-xz",
            names::DEFLATE => "zlib",
            names::Z => "x-compress",
            names::PACK200 => "x-java-pack200",
            names::SNAPPY_FRAMED => "x-snappy",
            names::SNAPPY_RAW => "x-snappy-raw",
            names::LZMA => "x-lzma",
            names::ZSTANDARD => "zstd",
            names::DEFLATE64 => "deflate64",
            _ => return OCTET_STREAM.clone(),
        };
        application(subtype)
    }
}
