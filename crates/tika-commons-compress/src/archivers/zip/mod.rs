// SPDX-License-Identifier: Apache-2.0

//! `org.apache.commons.compress.archivers.zip`: [`ZipFile`] (the central
//! directory) and [`ZipArchiveInputStream`] (the local headers, in
//! stream order), and [`ZipArchiveOutputStream`] for rebuilding one.

use std::fmt;
use std::io;

mod entry;
mod extra;
pub(crate) mod inflater;
mod input_stream;
mod output_stream;
mod zip_file;

pub use entry::{NameSource, ZipArchiveEntry};
pub use extra::ExtraField;
pub use input_stream::ZipArchiveInputStream;
pub use output_stream::ZipArchiveOutputStream;
pub use zip_file::{ArchiveChannel, BoundedChannelReader, ZipFile};

/// `ZipLong.LFH_SIG`.
pub(crate) const LFH_SIG: u32 = 0x0403_4b50;
/// `ZipLong.CFH_SIG`.
pub(crate) const CFH_SIG: u32 = 0x0201_4b50;
/// `ZipLong.DD_SIG`.
pub(crate) const DD_SIG: u32 = 0x0807_4b50;
/// `ZipLong.AED_SIG`.
pub(crate) const AED_SIG: u32 = 0x0806_4b50;
/// `ZipLong.SINGLE_SEGMENT_SPLIT_MARKER`.
pub(crate) const SINGLE_SEGMENT_SPLIT_MARKER: u32 = 0x3030_4b50;
/// `ZipArchiveOutputStream.EOCD_SIG`.
pub(crate) const EOCD_SIG: u32 = 0x0605_4b50;
/// `ZipArchiveOutputStream.ZIP64_EOCD_SIG`.
pub(crate) const ZIP64_EOCD_SIG: u32 = 0x0606_4b50;
/// `ZipArchiveOutputStream.ZIP64_EOCD_LOC_SIG`.
pub(crate) const ZIP64_EOCD_LOC_SIG: u32 = 0x0706_4b50;
/// `ZipConstants.ZIP64_MAGIC`.
pub(crate) const ZIP64_MAGIC: i64 = 0xFFFF_FFFF;
/// `ZipConstants.ZIP64_MAGIC_SHORT`.
pub(crate) const ZIP64_MAGIC_SHORT: i64 = 0xFFFF;

/// `ZipEntry.STORED`.
pub const STORED: i32 = 0;
/// `ZipEntry.DEFLATED`.
pub const DEFLATED: i32 = 8;

/// `ZipMethod` codes that name a method commons-compress knows.
pub mod method {
    pub const STORED: i32 = 0;
    pub const UNSHRINKING: i32 = 1;
    pub const EXPANDING_LEVEL_1: i32 = 2;
    pub const EXPANDING_LEVEL_2: i32 = 3;
    pub const EXPANDING_LEVEL_3: i32 = 4;
    pub const EXPANDING_LEVEL_4: i32 = 5;
    pub const IMPLODING: i32 = 6;
    pub const TOKENIZATION: i32 = 7;
    pub const DEFLATED: i32 = 8;
    pub const ENHANCED_DEFLATED: i32 = 9;
    pub const PKWARE_IMPLODING: i32 = 10;
    pub const BZIP2: i32 = 12;
    pub const LZMA: i32 = 14;
    pub const ZSTD_DEPRECATED: i32 = 20;
    pub const ZSTD: i32 = 93;
    pub const XZ: i32 = 95;
    pub const JPEG: i32 = 96;
    pub const WAVPACK: i32 = 97;
    pub const PPMD: i32 = 98;
    pub const AES_ENCRYPTED: i32 = 99;

    /// `ZipMethod.getMethodByCode(code)` is not `null`.
    pub fn is_known(code: i32) -> bool {
        matches!(
            code,
            STORED
                | UNSHRINKING
                | EXPANDING_LEVEL_1
                | EXPANDING_LEVEL_2
                | EXPANDING_LEVEL_3
                | EXPANDING_LEVEL_4
                | IMPLODING
                | TOKENIZATION
                | DEFLATED
                | ENHANCED_DEFLATED
                | PKWARE_IMPLODING
                | BZIP2
                | LZMA
                | ZSTD_DEPRECATED
                | ZSTD
                | XZ
                | JPEG
                | WAVPACK
                | PPMD
                | AES_ENCRYPTED
        )
    }

    /// `ZipMethod.isZstd(code)`.
    pub fn is_zstd(code: i32) -> bool {
        code == ZSTD || code == ZSTD_DEPRECATED
    }
}

/// `GeneralPurposeBit`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GeneralPurposeBit {
    language_encoding: bool,
    data_descriptor: bool,
    encryption: bool,
    strong_encryption: bool,
    sliding_dictionary_size: u32,
    number_of_shannon_fano_trees: u32,
}

impl GeneralPurposeBit {
    /// `GeneralPurposeBit.parse(data, offset)`.
    pub fn parse(data: &[u8], offset: usize) -> Self {
        let flag = u16::from_le_bytes([data[offset], data[offset + 1]]);
        GeneralPurposeBit {
            data_descriptor: flag & (1 << 3) != 0,
            language_encoding: flag & (1 << 11) != 0,
            strong_encryption: flag & (1 << 6) != 0,
            encryption: flag & 1 != 0,
            sliding_dictionary_size: if flag & (1 << 1) != 0 { 8192 } else { 4096 },
            number_of_shannon_fano_trees: if flag & (1 << 2) != 0 { 3 } else { 2 },
        }
    }

    /// `usesUTF8ForNames()` (bit 11).
    pub fn uses_utf8_for_names(&self) -> bool {
        self.language_encoding
    }

    /// `usesDataDescriptor()` (bit 3).
    pub fn uses_data_descriptor(&self) -> bool {
        self.data_descriptor
    }

    /// `usesEncryption()` (bit 0).
    pub fn uses_encryption(&self) -> bool {
        self.encryption
    }

    /// `usesStrongEncryption()` (bit 6).
    pub fn uses_strong_encryption(&self) -> bool {
        self.strong_encryption
    }

    /// `getSlidingDictionarySize()` (IMPLODING).
    pub fn sliding_dictionary_size(&self) -> u32 {
        self.sliding_dictionary_size
    }

    /// `getNumberOfShannonFanoTrees()` (IMPLODING).
    pub fn number_of_shannon_fano_trees(&self) -> u32 {
        self.number_of_shannon_fano_trees
    }
}

/// `UnsupportedZipFeatureException.Feature`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    Encryption,
    /// An unknown method, or a known one (`ZipMethod`) commons-compress
    /// cannot read.
    Method,
    DataDescriptor,
    Splitting,
    UnknownCompressedSize,
}

/// `UnsupportedZipFeatureException`: an `IOException` (carried in an
/// [`io::Error`], see [`unsupported_feature`]).
#[derive(Debug)]
pub struct UnsupportedZipFeatureException {
    feature: Feature,
    message: String,
}

impl UnsupportedZipFeatureException {
    pub fn feature(&self) -> Feature {
        self.feature
    }
}

impl fmt::Display for UnsupportedZipFeatureException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for UnsupportedZipFeatureException {}

/// The feature of the `UnsupportedZipFeatureException` `e` carries.
pub fn unsupported_feature(e: &io::Error) -> Option<Feature> {
    e.get_ref()
        .and_then(|r| r.downcast_ref::<UnsupportedZipFeatureException>())
        .map(|u| u.feature)
}

/// `new UnsupportedZipFeatureException(feature, entry)`.
pub(crate) fn unsupported(feature: Feature, entry: Option<&ZipArchiveEntry>) -> io::Error {
    let what = match feature {
        Feature::Encryption => "encryption",
        Feature::Method => "compression method",
        Feature::DataDescriptor => "data descriptor",
        Feature::Splitting => "splitting",
        Feature::UnknownCompressedSize => "unknown compressed size",
    };
    let message = match entry {
        Some(e) => format!(
            "Unsupported feature {what} used in entry {}",
            crate::archivers::zip::entry::sanitize(e.get_name())
        ),
        None => format!("Unsupported feature {what} used in archive."),
    };
    io::Error::other(UnsupportedZipFeatureException { feature, message })
}

/// `new UnsupportedZipFeatureException(ZipMethod, entry)`.
pub(crate) fn unsupported_method(entry: &ZipArchiveEntry) -> io::Error {
    io::Error::other(UnsupportedZipFeatureException {
        feature: Feature::Method,
        message: format!(
            "Unsupported compression method {} used in entry {}",
            entry.get_method(),
            crate::archivers::zip::entry::sanitize(entry.get_name())
        ),
    })
}

/// `ZipException(message)`.
pub(crate) fn zip_exception(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

/// `ZipArchiveInputStream.matches(signature, length)`: a local header,
/// an (empty archive's) end of central directory, or a split marker.
pub fn matches(signature: &[u8], length: usize) -> bool {
    if length < 4 {
        return false;
    }
    let sig = u32::from_le_bytes([signature[0], signature[1], signature[2], signature[3]]);
    sig == LFH_SIG || sig == EOCD_SIG || sig == DD_SIG || sig == SINGLE_SEGMENT_SPLIT_MARKER
}

/// `ZipUtil.supportsMethodOf`: the methods commons-compress reads.
pub(crate) fn supports_method_of(entry: &ZipArchiveEntry) -> bool {
    let m = entry.get_method();
    m == STORED
        || m == method::UNSHRINKING
        || m == method::IMPLODING
        || m == DEFLATED
        || m == method::ENHANCED_DEFLATED
        || m == method::BZIP2
        || method::is_zstd(m)
        || m == method::XZ
}

/// `ZipUtil.canHandleEntryData(entry)`.
pub(crate) fn can_handle_entry_data(entry: &ZipArchiveEntry) -> bool {
    !entry.get_general_purpose_bit().uses_encryption() && supports_method_of(entry)
}

/// `ZipUtil.checkRequestedFeatures(entry)`.
pub(crate) fn check_requested_features(entry: &ZipArchiveEntry) -> io::Result<()> {
    if entry.get_general_purpose_bit().uses_encryption() {
        return Err(unsupported(Feature::Encryption, Some(entry)));
    }
    if !supports_method_of(entry) {
        if !method::is_known(entry.get_method()) {
            return Err(unsupported(Feature::Method, Some(entry)));
        }
        return Err(unsupported_method(entry));
    }
    Ok(())
}

/// A method commons-compress reads but this port does not yet: reading
/// such an entry's data fails.
pub(crate) fn not_ported(entry: &ZipArchiveEntry) -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        format!(
            "zip compression method {} is not ported to tika-rs yet",
            entry.get_method()
        ),
    )
}

pub(crate) fn u16_le(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

pub(crate) fn u32_le(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

/// `ZipEightByteInteger.getLongValue(b, off)` (may be negative).
pub(crate) fn i64_le(b: &[u8], off: usize) -> i64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[off..off + 8]);
    i64::from_le_bytes(a)
}
