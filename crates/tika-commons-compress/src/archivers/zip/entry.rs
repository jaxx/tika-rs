// SPDX-License-Identifier: Apache-2.0

//! `ZipArchiveEntry`.

use super::GeneralPurposeBit;
use super::extra::{self, ExtraField};

/// `ZipArchiveEntry.NameSource`: where the entry's name came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NameSource {
    /// The header's name bytes, decoded with the archive's encoding.
    #[default]
    Name,
    /// The header's name bytes, flagged (bit 11) as UTF-8.
    NameWithEfsFlag,
    /// The Unicode path extra field (`0x7075`).
    UnicodeExtraField,
}

/// `ArchiveEntry.SIZE_UNKNOWN`.
pub const SIZE_UNKNOWN: i64 = -1;
/// `EntryStreamOffsets.OFFSET_UNKNOWN`.
pub const OFFSET_UNKNOWN: i64 = -1;

/// `ZipArchiveEntry`: one entry of a zip archive, from a central directory
/// record (with its local header) or a local header alone.
#[derive(Debug, Clone)]
pub struct ZipArchiveEntry {
    name: String,
    raw_name: Option<Vec<u8>>,
    name_source: NameSource,
    method: i32,
    size: i64,
    compressed_size: i64,
    crc: i64,
    dos_time: Option<u32>,
    general_purpose_bit: GeneralPurposeBit,
    raw_flag: u16,
    version_made_by: u16,
    version_required: u16,
    platform: u16,
    internal_attributes: u16,
    external_attributes: u32,
    disk_number_start: i64,
    local_header_offset: i64,
    data_offset: i64,
    comment: Option<String>,
    /// `null` until extra data is set (Java's `extraFields == null`)
    extra_fields: Option<Vec<ExtraField>>,
    unparseable_extra: Option<ExtraField>,
}

impl Default for ZipArchiveEntry {
    fn default() -> Self {
        Self::new("")
    }
}

impl ZipArchiveEntry {
    /// `new ZipArchiveEntry(name)`.
    pub fn new(name: &str) -> Self {
        ZipArchiveEntry {
            name: name.to_string(),
            raw_name: None,
            name_source: NameSource::Name,
            method: -1,
            size: SIZE_UNKNOWN,
            compressed_size: SIZE_UNKNOWN,
            crc: -1,
            dos_time: None,
            general_purpose_bit: GeneralPurposeBit::default(),
            raw_flag: 0,
            version_made_by: 0,
            version_required: 0,
            platform: 0,
            internal_attributes: 0,
            external_attributes: 0,
            disk_number_start: 0,
            local_header_offset: OFFSET_UNKNOWN,
            data_offset: OFFSET_UNKNOWN,
            comment: None,
            extra_fields: None,
            unparseable_extra: None,
        }
    }

    pub fn get_name(&self) -> &str {
        &self.name
    }

    /// `setName(name)`: Java turns `\` into `/` only for entries made on
    /// MS-DOS from a `File`; a name read from an archive is kept as is.
    pub(crate) fn set_name(&mut self, name: String) {
        self.name = name;
    }

    /// `setName(name, rawName)`.
    pub(crate) fn set_name_raw(&mut self, name: String, raw_name: Vec<u8>) {
        self.name = name;
        self.raw_name = Some(raw_name);
    }

    /// `getRawName()`: the name bytes as stored in the archive.
    pub fn get_raw_name(&self) -> Option<&[u8]> {
        self.raw_name.as_deref()
    }

    pub fn get_name_source(&self) -> NameSource {
        self.name_source
    }

    pub(crate) fn set_name_source(&mut self, source: NameSource) {
        self.name_source = source;
    }

    /// `isDirectory()`: the name ends with `/`.
    pub fn is_directory(&self) -> bool {
        self.name.ends_with('/')
    }

    /// `getMethod()`: the compression method code, -1 when unknown.
    pub fn get_method(&self) -> i32 {
        self.method
    }

    pub(crate) fn set_method(&mut self, method: i32) {
        self.method = method;
    }

    /// `getSize()`: the uncompressed size, [`SIZE_UNKNOWN`] when unknown.
    pub fn get_size(&self) -> i64 {
        self.size
    }

    pub(crate) fn set_size(&mut self, size: i64) {
        self.size = size;
    }

    /// `getCompressedSize()`, [`SIZE_UNKNOWN`] when unknown.
    pub fn get_compressed_size(&self) -> i64 {
        self.compressed_size
    }

    pub(crate) fn set_compressed_size(&mut self, size: i64) {
        self.compressed_size = size;
    }

    /// `getCrc()`, -1 when unknown.
    pub fn get_crc(&self) -> i64 {
        self.crc
    }

    pub(crate) fn set_crc(&mut self, crc: i64) {
        self.crc = crc;
    }

    /// The MS-DOS date and time of the header (`setTime(dosToJavaTime(..))`
    /// in Java; converted where the time is used).
    pub fn get_dos_time(&self) -> Option<u32> {
        self.dos_time
    }

    pub(crate) fn set_dos_time(&mut self, time: u32) {
        self.dos_time = Some(time);
    }

    pub fn get_general_purpose_bit(&self) -> GeneralPurposeBit {
        self.general_purpose_bit
    }

    pub(crate) fn set_general_purpose_bit(&mut self, gp: GeneralPurposeBit) {
        self.general_purpose_bit = gp;
    }

    /// `getRawFlag()`: the general purpose flags as stored.
    pub fn get_raw_flag(&self) -> u16 {
        self.raw_flag
    }

    pub(crate) fn set_raw_flag(&mut self, flag: u16) {
        self.raw_flag = flag;
    }

    pub fn get_version_made_by(&self) -> u16 {
        self.version_made_by
    }

    pub(crate) fn set_version_made_by(&mut self, v: u16) {
        self.version_made_by = v;
    }

    pub fn get_version_required(&self) -> u16 {
        self.version_required
    }

    pub(crate) fn set_version_required(&mut self, v: u16) {
        self.version_required = v;
    }

    /// `getPlatform()`: 0 (FAT) or 3 (Unix), from "version made by".
    pub fn get_platform(&self) -> u16 {
        self.platform
    }

    pub(crate) fn set_platform(&mut self, platform: u16) {
        self.platform = platform;
    }

    pub fn get_internal_attributes(&self) -> u16 {
        self.internal_attributes
    }

    pub(crate) fn set_internal_attributes(&mut self, v: u16) {
        self.internal_attributes = v;
    }

    pub fn get_external_attributes(&self) -> u32 {
        self.external_attributes
    }

    pub(crate) fn set_external_attributes(&mut self, v: u32) {
        self.external_attributes = v;
    }

    pub fn get_disk_number_start(&self) -> i64 {
        self.disk_number_start
    }

    pub(crate) fn set_disk_number_start(&mut self, v: i64) {
        self.disk_number_start = v;
    }

    /// `getLocalHeaderOffset()`.
    pub fn get_local_header_offset(&self) -> i64 {
        self.local_header_offset
    }

    pub(crate) fn set_local_header_offset(&mut self, v: i64) {
        self.local_header_offset = v;
    }

    /// `getDataOffset()`, [`OFFSET_UNKNOWN`] until known.
    pub fn get_data_offset(&self) -> i64 {
        self.data_offset
    }

    pub(crate) fn set_data_offset(&mut self, v: i64) {
        self.data_offset = v;
    }

    pub fn get_comment(&self) -> Option<&str> {
        self.comment.as_deref()
    }

    pub(crate) fn set_comment(&mut self, comment: String) {
        self.comment = Some(comment);
    }

    /// `getExtraFields(true)`: the parsed extra fields, the unparseable
    /// rest last.
    pub fn get_extra_fields(&self) -> Vec<&ExtraField> {
        let mut out: Vec<&ExtraField> = self.extra_fields.iter().flatten().collect();
        out.extend(self.unparseable_extra.as_ref());
        out
    }

    /// `getExtraField(headerId)`.
    pub fn get_extra_field(&self, header_id: u16) -> Option<&ExtraField> {
        self.extra_fields
            .iter()
            .flatten()
            .find(|f| f.header_id() == header_id)
    }

    pub(crate) fn get_extra_field_mut(&mut self, header_id: u16) -> Option<&mut ExtraField> {
        self.extra_fields
            .iter_mut()
            .flatten()
            .find(|f| f.header_id() == header_id)
    }

    /// `setExtra(localExtraData)`: the local header's extra fields merged
    /// into those already read (best effort: nothing fails).
    pub(crate) fn set_extra(&mut self, data: &[u8]) {
        let fields = extra::parse(data, true);
        self.merge_extra_fields(fields, true);
    }

    /// `setCentralDirectoryExtra(data)`.
    pub(crate) fn set_central_directory_extra(&mut self, data: &[u8]) {
        let fields = extra::parse(data, false);
        self.merge_extra_fields(fields, false);
    }

    /// `mergeExtraFields(fields, local)`.
    fn merge_extra_fields(&mut self, fields: Vec<ExtraField>, local: bool) {
        if self.extra_fields.is_none() {
            // setExtraFields(fields)
            let (unparseable, parsed): (Vec<_>, Vec<_>) = fields
                .into_iter()
                .partition(|f| matches!(f, ExtraField::Unparseable { .. }));
            self.extra_fields = Some(parsed);
            self.unparseable_extra = unparseable.into_iter().last();
            return;
        }
        for element in fields {
            if matches!(element, ExtraField::Unparseable { .. }) {
                match &mut self.unparseable_extra {
                    Some(existing) => existing.reparse_from(&element, local),
                    None => self.unparseable_extra = Some(element),
                }
                continue;
            }
            match self.get_extra_field_mut(element.header_id()) {
                Some(existing) => existing.reparse_from(&element, local),
                None => self.extra_fields.get_or_insert_with(Vec::new).push(element),
            }
        }
    }
}

/// `ArchiveUtils.sanitize(name)`: printable, at most 255 characters
/// (for messages).
pub(crate) fn sanitize(s: &str) -> String {
    let mut chars: Vec<char> = s.chars().collect();
    if chars.len() > 255 {
        chars.truncate(252);
        chars.extend(['.', '.', '.']);
    }
    chars
        .into_iter()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}
