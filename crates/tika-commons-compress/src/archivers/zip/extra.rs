// SPDX-License-Identifier: Apache-2.0

//! Extra fields: `ExtraFieldUtils.parse` in `BEST_EFFORT` mode, the
//! fields whose values the readers use (`Zip64ExtendedInformationExtraField`,
//! `UnicodePathExtraField`, `UnicodeCommentExtraField`), and
//! `ZipUtil.setNameAndCommentFromExtraFields`.
//!
//! Best effort never fails: a field that does not parse is kept as an
//! unrecognized one with its bytes, and a length running past the data
//! makes the rest one unparseable field. The other fields commons-compress
//! knows (ASi, extended timestamp, new Unix, NTFS, the PKWARE strong
//! encryption headers, JAR marker, alignment) are kept with their bytes:
//! their values are not used yet.

use super::entry::{NameSource, ZipArchiveEntry};
use super::{i64_le, u16_le, u32_le};
use crate::utils::{crc32, decode_utf8};

/// `Zip64ExtendedInformationExtraField.HEADER_ID`.
pub const ZIP64_HEADER_ID: u16 = 0x0001;
/// `UnicodePathExtraField.UPATH_ID`.
pub const UPATH_ID: u16 = 0x7075;
/// `UnicodeCommentExtraField.UCOM_ID`.
pub const UCOM_ID: u16 = 0x6375;

/// One extra field of an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtraField {
    /// `Zip64ExtendedInformationExtraField`.
    Zip64(Zip64Field),
    /// `UnicodePathExtraField`: the name in UTF-8, for the original name
    /// bytes whose CRC-32 is `name_crc32`.
    UnicodePath {
        name_crc32: u32,
        unicode_name: Vec<u8>,
    },
    /// `UnicodeCommentExtraField`.
    UnicodeComment {
        name_crc32: u32,
        unicode_name: Vec<u8>,
    },
    /// Any other field, or a known one that did not parse
    /// (`UnrecognizedExtraField`), with its data.
    Other {
        header_id: u16,
        local_data: Option<Vec<u8>>,
        central_data: Option<Vec<u8>>,
    },
    /// `UnparseableExtraFieldData`: the bytes from a field whose length
    /// runs past the end of the extra data.
    Unparseable { data: Vec<u8> },
}

/// The values of a `Zip64ExtendedInformationExtraField`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Zip64Field {
    pub size: Option<i64>,
    pub compressed_size: Option<i64>,
    pub relative_header_offset: Option<i64>,
    pub disk_start: Option<u32>,
    /// kept for `reparseCentralDirectoryData`
    raw_central_directory_data: Option<Vec<u8>>,
}

/// `ZipException` from a field's parse.
struct Malformed;

impl Zip64Field {
    /// `parseFromLocalFileData`: both sizes, then the offset and the disk
    /// if there is room.
    fn parse_from_local(buffer: &[u8]) -> Result<Self, Malformed> {
        let mut f = Zip64Field::default();
        f.parse_local_into(buffer)?;
        Ok(f)
    }

    fn parse_local_into(&mut self, buffer: &[u8]) -> Result<(), Malformed> {
        if buffer.is_empty() {
            // no local file data at all
            return Ok(());
        }
        if buffer.len() < 16 {
            // LFH_MUST_HAVE_BOTH_SIZES_MSG
            return Err(Malformed);
        }
        self.size = Some(i64_le(buffer, 0));
        self.compressed_size = Some(i64_le(buffer, 8));
        let mut offset = 16;
        let mut remaining = buffer.len() - 16;
        if remaining >= 8 {
            self.relative_header_offset = Some(i64_le(buffer, offset));
            offset += 8;
            remaining -= 8;
        }
        if remaining >= 4 {
            self.disk_start = Some(u32_le(buffer, offset));
        }
        Ok(())
    }

    /// `parseFromCentralDirectoryData`: what can be told without knowing
    /// which header values overflowed (see [`reparse_central`](Self::reparse_central)).
    fn parse_from_central(buffer: &[u8]) -> Self {
        let mut f = Zip64Field {
            raw_central_directory_data: Some(buffer.to_vec()),
            ..Zip64Field::default()
        };
        let length = buffer.len();
        if length >= 3 * 8 + 4 {
            // at least 16 bytes: cannot fail
            let _ = f.parse_local_into(buffer);
        } else if length == 3 * 8 {
            f.size = Some(i64_le(buffer, 0));
            f.compressed_size = Some(i64_le(buffer, 8));
            f.relative_header_offset = Some(i64_le(buffer, 16));
        } else if length % 8 == 4 {
            f.disk_start = Some(u32_le(buffer, length - 4));
        }
        f
    }

    /// `reparseCentralDirectoryData(hasUncompressedSize, hasCompressedSize,
    /// hasRelativeHeaderOffset, hasDiskStart)`: the central directory data
    /// holds just the values whose header field is the zip64 magic, in
    /// this order. Too little data is a `ZipException`.
    pub(crate) fn reparse_central(
        &mut self,
        has_uncompressed_size: bool,
        has_compressed_size: bool,
        has_relative_header_offset: bool,
        has_disk_start: bool,
    ) -> Result<(), String> {
        let Some(raw) = self.raw_central_directory_data.clone() else {
            return Ok(());
        };
        let expected = usize::from(has_uncompressed_size) * 8
            + usize::from(has_compressed_size) * 8
            + usize::from(has_relative_header_offset) * 8
            + usize::from(has_disk_start) * 4;
        if raw.len() < expected {
            return Err(format!(
                "Central directory zip64 extended information extra field's length doesn't \
                 match central directory data.  Expected length {expected} but is {}",
                raw.len()
            ));
        }
        let mut offset = 0;
        if has_uncompressed_size {
            self.size = Some(i64_le(&raw, offset));
            offset += 8;
        }
        if has_compressed_size {
            self.compressed_size = Some(i64_le(&raw, offset));
            offset += 8;
        }
        if has_relative_header_offset {
            self.relative_header_offset = Some(i64_le(&raw, offset));
            offset += 8;
        }
        if has_disk_start {
            self.disk_start = Some(u32_le(&raw, offset));
        }
        Ok(())
    }
}

impl ExtraField {
    /// `getHeaderId()`.
    pub fn header_id(&self) -> u16 {
        match self {
            ExtraField::Zip64(_) => ZIP64_HEADER_ID,
            ExtraField::UnicodePath { .. } => UPATH_ID,
            ExtraField::UnicodeComment { .. } => UCOM_ID,
            ExtraField::Other { header_id, .. } => *header_id,
            // UnparseableExtraFieldData.HEADER
            ExtraField::Unparseable { .. } => 0xACC1,
        }
    }

    /// `existing.parseFrom...(element's data)` in `mergeExtraFields`: a
    /// field read again from the local header (or the central directory)
    /// takes that header's values, or becomes unrecognized where they do
    /// not parse. Re-parsing the element's own data gives the element.
    pub(crate) fn reparse_from(&mut self, element: &ExtraField, _local: bool) {
        *self = element.clone();
    }
}

/// `ExtraFieldUtils.parse(data, local, ExtraFieldParsingMode.BEST_EFFORT)`.
pub(crate) fn parse(data: &[u8], local: bool) -> Vec<ExtraField> {
    let mut v = Vec::new();
    let mut start = 0usize;
    let data_length = data.len();
    while start + 4 <= data_length {
        let header_id = u16_le(data, start);
        let length = usize::from(u16_le(data, start + 2));
        if start + 4 + length > data_length {
            // UnparseableExtraField.READ: the rest is one field
            v.push(ExtraField::Unparseable {
                data: data[start..].to_vec(),
            });
            break;
        }
        let body = &data[start + 4..start + 4 + length];
        v.push(fill(header_id, body, local));
        start += length + 4;
    }
    v
}

/// `fillAndMakeUnrecognizedOnError(createExtraField(headerId), ...)`.
fn fill(header_id: u16, body: &[u8], local: bool) -> ExtraField {
    let parsed = match header_id {
        ZIP64_HEADER_ID => {
            if local {
                Zip64Field::parse_from_local(body).map(ExtraField::Zip64)
            } else {
                Ok(ExtraField::Zip64(Zip64Field::parse_from_central(body)))
            }
        }
        UPATH_ID => parse_unicode(body).map(|(name_crc32, unicode_name)| ExtraField::UnicodePath {
            name_crc32,
            unicode_name,
        }),
        UCOM_ID => {
            parse_unicode(body).map(|(name_crc32, unicode_name)| ExtraField::UnicodeComment {
                name_crc32,
                unicode_name,
            })
        }
        _ => Err(Malformed),
    };
    parsed.unwrap_or_else(|Malformed| ExtraField::Other {
        header_id,
        local_data: local.then(|| body.to_vec()),
        central_data: (!local).then(|| body.to_vec()),
    })
}

/// `AbstractUnicodeExtraField.parseFromLocalFileData`: version 1, the
/// CRC-32 of the original bytes, the UTF-8 bytes.
fn parse_unicode(buffer: &[u8]) -> Result<(u32, Vec<u8>), Malformed> {
    if buffer.len() < 5 {
        // "UniCode path extra data must have at least 5 bytes."
        return Err(Malformed);
    }
    if buffer[0] != 0x01 {
        // "Unsupported version [..] for UniCode path extra data."
        return Err(Malformed);
    }
    Ok((u32_le(buffer, 1), buffer[5..].to_vec()))
}

/// `ZipUtil.setNameAndCommentFromExtraFields(ze, originalNameBytes,
/// commentBytes)`: the Unicode path (and comment) fields replace the
/// name (and comment) when their CRC-32 matches the original bytes.
pub(crate) fn set_name_and_comment_from_extra_fields(
    ze: &mut ZipArchiveEntry,
    original_name_bytes: &[u8],
    comment_bytes: Option<&[u8]>,
) {
    let new_name = match ze.get_extra_field(UPATH_ID) {
        Some(ExtraField::UnicodePath {
            name_crc32,
            unicode_name,
        }) => unicode_if_original_matches(*name_crc32, unicode_name, original_name_bytes),
        _ => None,
    };
    if let Some(name) = new_name {
        ze.set_name(name);
        ze.set_name_source(NameSource::UnicodeExtraField);
    }
    if let Some(comment_bytes) = comment_bytes.filter(|c| !c.is_empty()) {
        let new_comment = match ze.get_extra_field(UCOM_ID) {
            Some(ExtraField::UnicodeComment {
                name_crc32,
                unicode_name,
            }) => unicode_if_original_matches(*name_crc32, unicode_name, comment_bytes),
            _ => None,
        };
        if let Some(comment) = new_comment {
            ze.set_comment(comment);
        }
    }
}

fn unicode_if_original_matches(name_crc32: u32, unicode: &[u8], original: &[u8]) -> Option<String> {
    (crc32(original) == name_crc32).then(|| decode_utf8(unicode))
}
