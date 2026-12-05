// SPDX-License-Identifier: Apache-2.0

//! `ZipFile`: an archive read through its central directory.

use std::collections::HashMap;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::Mutex;

use super::entry::{NameSource, OFFSET_UNKNOWN, ZipArchiveEntry};
use super::extra::{self, ExtraField, ZIP64_HEADER_ID};
use super::inflater::InflaterInputStream;
use super::{
    CFH_SIG, DEFLATED, EOCD_SIG, GeneralPurposeBit, LFH_SIG, STORED, ZIP64_EOCD_LOC_SIG,
    ZIP64_EOCD_SIG, ZIP64_MAGIC, ZIP64_MAGIC_SHORT, can_handle_entry_data,
    check_requested_features, not_ported, u16_le, u32_le, zip_exception,
};
use crate::utils::{decode_utf8, eof, read_fully, read_range};

/// A channel an archive is read from (`SeekableByteChannel`).
pub trait ArchiveChannel: Read + Seek + Send {}

impl<T: Read + Seek + Send> ArchiveChannel for T {}

const CFH_LEN: usize = 42;
/// `ZipFile.MIN_EOCD_SIZE`.
pub(crate) const MIN_EOCD_SIZE: u64 = 22;
const MAX_EOCD_SIZE: u64 = MIN_EOCD_SIZE + 0xFFFF;
const CFD_LENGTH_OFFSET: i64 = 12;
const ZIP64_EOCDL_LENGTH: u64 = 20;
const ZIP64_EOCDL_LOCATOR_OFFSET: i64 = 8;
const ZIP64_EOCD_CFD_LOCATOR_OFFSET: i64 = 48;
const LFH_OFFSET_FOR_FILENAME_LENGTH: i64 = 26;

/// `ZipFile`, built as `ZipFile.builder().setSeekableByteChannel(channel)`
/// does: entry names decoded as UTF-8 (bad bytes become `?`), Unicode
/// extra fields used, local headers read. A split archive is not
/// supported.
pub struct ZipFile {
    archive: Mutex<Box<dyn ArchiveChannel>>,
    entries: Vec<ZipArchiveEntry>,
    name_map: HashMap<String, Vec<usize>>,
    first_local_file_header_offset: i64,
}

impl std::fmt::Debug for ZipFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ZipFile")
            .field("entries", &self.entries.len())
            .finish_non_exhaustive()
    }
}

/// The state of reading the central directory.
struct Reader<'a> {
    archive: &'a mut dyn ArchiveChannel,
    size: u64,
    entries: Vec<ZipArchiveEntry>,
    /// entries without the UTF-8 flag: their raw name and comment bytes
    no_utf8_flag: Vec<(usize, Vec<u8>, Vec<u8>)>,
    central_directory_start_offset: i64,
    first_local_file_header_offset: i64,
}

impl ZipFile {
    /// Opens the archive in `channel`, reading its central directory and
    /// local headers. Errors are Java's (an `IOException` "Error reading
    /// Zip content from ..." wrapping the cause).
    pub fn open<C: ArchiveChannel + 'static>(channel: C) -> io::Result<ZipFile> {
        let mut archive: Box<dyn ArchiveChannel> = Box::new(channel);
        let size = archive.seek(SeekFrom::End(0))?;
        let mut reader = Reader {
            archive: archive.as_mut(),
            size,
            entries: Vec::new(),
            no_utf8_flag: Vec::new(),
            central_directory_start_offset: 0,
            first_local_file_header_offset: 0,
        };
        let read = reader
            .populate_from_central_directory()
            .and_then(|()| reader.resolve_local_file_header_data());
        if let Err(e) = read {
            return Err(io::Error::new(
                e.kind(),
                ZipOpenError {
                    message: "Error reading Zip content from a channel".to_string(),
                    cause: e,
                },
            ));
        }
        let entries = std::mem::take(&mut reader.entries);
        let first_local_file_header_offset = reader.first_local_file_header_offset;
        // fillNameMap
        let mut name_map: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, e) in entries.iter().enumerate() {
            name_map
                .entry(e.get_name().to_string())
                .or_default()
                .push(i);
        }
        Ok(ZipFile {
            archive: Mutex::new(archive),
            entries,
            name_map,
            first_local_file_header_offset,
        })
    }

    /// `getEntries()`: the entries in central directory order.
    pub fn get_entries(&self) -> &[ZipArchiveEntry] {
        &self.entries
    }

    /// `getEntriesInPhysicalOrder()`: by disk, then local header offset.
    pub fn get_entries_in_physical_order(&self) -> Vec<&ZipArchiveEntry> {
        let mut all: Vec<&ZipArchiveEntry> = self.entries.iter().collect();
        all.sort_by_key(|e| (e.get_disk_number_start(), e.get_local_header_offset()));
        all
    }

    /// `getEntry(name)`: the first entry of that name.
    pub fn get_entry(&self, name: &str) -> Option<&ZipArchiveEntry> {
        self.name_map
            .get(name)
            .and_then(|v| v.first())
            .map(|&i| &self.entries[i])
    }

    /// `getEntries(name)`: every entry of that name, in central directory
    /// order.
    pub fn get_entries_named(&self, name: &str) -> Vec<&ZipArchiveEntry> {
        self.name_map
            .get(name)
            .map(|v| v.iter().map(|&i| &self.entries[i]).collect())
            .unwrap_or_default()
    }

    /// `getFirstLocalFileHeaderOffset()`: where the archive starts in the
    /// channel (data before it, as a self-extracting stub, is skipped).
    pub fn get_first_local_file_header_offset(&self) -> i64 {
        self.first_local_file_header_offset
    }

    /// `canReadEntryData(entry)`.
    pub fn can_read_entry_data(&self, entry: &ZipArchiveEntry) -> bool {
        can_handle_entry_data(entry)
    }

    /// `getInputStream(entry)`: the entry's uncompressed data. Stored and
    /// deflated entries are read; the other methods commons-compress
    /// supports are not ported yet (an error when read).
    pub fn get_input_stream(&self, entry: &ZipArchiveEntry) -> io::Result<Box<dyn Read + '_>> {
        check_requested_features(entry)?;
        let raw = self.get_raw_input_stream(entry)?;
        match entry.get_method() {
            STORED => Ok(Box::new(raw)),
            DEFLATED => Ok(Box::new(InflaterInputStream::new(raw))),
            // UNSHRINKING, IMPLODING, BZIP2, ENHANCED_DEFLATED, ZSTD, XZ
            // (checkRequestedFeatures let only supported methods through)
            _ => Err(not_ported(entry)),
        }
    }

    /// `getRawInputStream(entry)`: the entry's stored bytes.
    pub fn get_raw_input_stream(
        &self,
        entry: &ZipArchiveEntry,
    ) -> io::Result<BoundedChannelReader<'_>> {
        let start = entry.get_data_offset();
        if start == OFFSET_UNKNOWN {
            return Err(io::Error::other("unknown data offset"));
        }
        let remaining = entry.get_compressed_size();
        if start < 0 || remaining < 0 || start.checked_add(remaining).is_none() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Corrupted archive, stream boundaries are out of range",
            ));
        }
        Ok(BoundedChannelReader {
            archive: &self.archive,
            loc: start as u64,
            end: (start + remaining) as u64,
        })
    }
}

/// The cause of a failed open, under Java's "Error reading Zip content
/// from ..." message.
#[derive(Debug)]
struct ZipOpenError {
    message: String,
    cause: io::Error,
}

impl std::fmt::Display for ZipOpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ZipOpenError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.cause)
    }
}

/// `BoundedSeekableByteChannelInputStream`: reads `[loc, end)` of the
/// channel, positioning it for each read.
pub struct BoundedChannelReader<'a> {
    archive: &'a Mutex<Box<dyn ArchiveChannel>>,
    loc: u64,
    end: u64,
}

impl Read for BoundedChannelReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.loc >= self.end || buf.is_empty() {
            return Ok(0);
        }
        let max = buf
            .len()
            .min((self.end - self.loc).min(usize::MAX as u64) as usize);
        let mut archive = self
            .archive
            .lock()
            .map_err(|_| io::Error::other("archive lock poisoned"))?;
        archive.seek(SeekFrom::Start(self.loc))?;
        let n = archive.read(&mut buf[..max])?;
        self.loc += n as u64;
        Ok(n)
    }
}

impl Reader<'_> {
    fn position(&mut self) -> io::Result<u64> {
        self.archive.stream_position()
    }

    fn set_position(&mut self, pos: u64) -> io::Result<()> {
        self.archive.seek(SeekFrom::Start(pos)).map(|_| ())
    }

    /// `IOUtils.readFully(archive, buf)`: an `EOFException` if short.
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        let n = read_fully(&mut self.archive, buf)?;
        if n < buf.len() { Err(eof()) } else { Ok(()) }
    }

    fn read_word(&mut self) -> io::Result<u32> {
        let mut b = [0u8; 4];
        self.read_exact(&mut b)?;
        Ok(u32::from_le_bytes(b))
    }

    fn read_dword(&mut self) -> io::Result<i64> {
        let mut b = [0u8; 8];
        self.read_exact(&mut b)?;
        Ok(i64::from_le_bytes(b))
    }

    /// `skipBytes(count)`: past the end is an `EOFException`.
    fn skip_bytes(&mut self, count: i64) -> io::Result<()> {
        let new_position = self.position()? as i64 + count;
        if new_position > self.size as i64 {
            return Err(eof());
        }
        self.set_position(new_position as u64)
    }

    /// `tryToLocateSignature(MIN_EOCD_SIZE, MAX_EOCD_SIZE, EOCD_SIG)`:
    /// searches backwards from the last place the record fits.
    fn try_to_locate_signature(
        &mut self,
        min_distance_from_end: u64,
        max_distance_from_end: u64,
        sig: u32,
    ) -> io::Result<bool> {
        let sig = sig.to_le_bytes();
        let Some(mut off) = self.size.checked_sub(min_distance_from_end) else {
            return Ok(false);
        };
        let stop_searching = self.size.saturating_sub(max_distance_from_end);
        // the bytes that may hold the record, read once
        self.set_position(stop_searching)?;
        let window = read_range(&mut self.archive, (self.size - stop_searching) as usize)?;
        loop {
            let i = (off - stop_searching) as usize;
            if i + 4 > window.len() {
                // EOFException while reading the word
                return Ok(false);
            }
            if window[i..i + 4] == sig {
                self.set_position(off)?;
                return Ok(true);
            }
            if off == stop_searching {
                return Ok(false);
            }
            off -= 1;
        }
    }

    /// `positionAtEndOfCentralDirectoryRecord`: whether a zip64 locator
    /// precedes it (the channel is then at the locator).
    fn position_at_end_of_central_directory_record(&mut self) -> io::Result<bool> {
        if !self.try_to_locate_signature(MIN_EOCD_SIZE, MAX_EOCD_SIZE, EOCD_SIG)? {
            return Err(zip_exception("Archive is not a ZIP archive"));
        }
        let mut found64 = false;
        let position = self.position()?;
        if position > ZIP64_EOCDL_LENGTH {
            self.set_position(position - ZIP64_EOCDL_LENGTH)?;
            let word = self.read_word()?;
            found64 = word == ZIP64_EOCD_LOC_SIG;
            if !found64 {
                self.set_position(position)?;
            } else {
                let p = self.position()?;
                self.set_position(p - 4)?;
            }
        }
        Ok(found64)
    }

    fn position_at_central_directory(&mut self) -> io::Result<()> {
        if self.position_at_end_of_central_directory_record()? {
            self.position_at_central_directory64()
        } else {
            self.position_at_central_directory32()
        }
    }

    fn position_at_central_directory32(&mut self) -> io::Result<()> {
        let end_of_central_directory_record_offset = self.position()? as i64;
        self.skip_bytes(CFD_LENGTH_OFFSET)?;
        let central_directory_length = i64::from(self.read_word()?);
        let central_directory_start_relative_offset = i64::from(self.read_word()?);
        self.first_local_file_header_offset = (end_of_central_directory_record_offset
            - central_directory_length
            - central_directory_start_relative_offset)
            .max(0);
        let target = central_directory_start_relative_offset + self.first_local_file_header_offset;
        self.set_position(target as u64)
    }

    fn position_at_central_directory64(&mut self) -> io::Result<()> {
        self.skip_bytes(4)?;
        self.skip_bytes(ZIP64_EOCDL_LOCATOR_OFFSET - 4)?;
        let eocd = self.read_dword()?;
        self.set_position_signed(eocd)?;
        if self.read_word()? != ZIP64_EOCD_SIG {
            return Err(zip_exception(
                "Archive's ZIP64 end of central directory locator is corrupt.",
            ));
        }
        self.skip_bytes(ZIP64_EOCD_CFD_LOCATOR_OFFSET - 4)?;
        let start = self.read_dword()?;
        self.set_position_signed(start)
    }

    /// `channel.position(long)`: a negative position is an
    /// `IllegalArgumentException` (a runtime exception that escapes the
    /// open; reported as an error here).
    fn set_position_signed(&mut self, pos: i64) -> io::Result<()> {
        if pos < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "negative channel position",
            ));
        }
        self.set_position(pos as u64)
    }

    /// `populateFromCentralDirectory()`.
    fn populate_from_central_directory(&mut self) -> io::Result<()> {
        self.position_at_central_directory()?;
        self.central_directory_start_offset = self.position()? as i64;
        let mut sig = self.read_word()?;
        if sig != CFH_SIG && self.starts_with_local_file_header()? {
            return Err(io::Error::other(
                "Central directory is empty, can't expand corrupt archive.",
            ));
        }
        while sig == CFH_SIG {
            self.read_central_directory_entry()?;
            sig = self.read_word()?;
        }
        Ok(())
    }

    /// `readCentralDirectoryEntry(noUTF8Flag)`.
    fn read_central_directory_entry(&mut self) -> io::Result<()> {
        let mut cfh = [0u8; CFH_LEN];
        self.read_exact(&mut cfh)?;
        let mut off = 0;
        let mut ze = ZipArchiveEntry::new("");
        let version_made_by = u16_le(&cfh, off);
        off += 2;
        ze.set_version_made_by(version_made_by);
        ze.set_platform(to_platform(version_made_by));
        ze.set_version_required(u16_le(&cfh, off));
        off += 2;
        let gp_flag = GeneralPurposeBit::parse(&cfh, off);
        let has_utf8_flag = gp_flag.uses_utf8_for_names();
        if has_utf8_flag {
            ze.set_name_source(NameSource::NameWithEfsFlag);
        }
        ze.set_general_purpose_bit(gp_flag);
        ze.set_raw_flag(u16_le(&cfh, off));
        off += 2;
        ze.set_method(i32::from(u16_le(&cfh, off)));
        off += 2;
        ze.set_dos_time(u32_le(&cfh, off));
        off += 4;
        ze.set_crc(i64::from(u32_le(&cfh, off)));
        off += 4;
        ze.set_compressed_size(i64::from(u32_le(&cfh, off)));
        off += 4;
        ze.set_size(i64::from(u32_le(&cfh, off)));
        off += 4;
        let file_name_len = usize::from(u16_le(&cfh, off));
        off += 2;
        let extra_len = usize::from(u16_le(&cfh, off));
        off += 2;
        let comment_len = usize::from(u16_le(&cfh, off));
        off += 2;
        ze.set_disk_number_start(i64::from(u16_le(&cfh, off)));
        off += 2;
        ze.set_internal_attributes(u16_le(&cfh, off));
        off += 2;
        ze.set_external_attributes(u32_le(&cfh, off));
        off += 4;
        let file_name = read_range(&mut self.archive, file_name_len)?;
        if file_name.len() < file_name_len {
            return Err(eof());
        }
        // the archive's encoding is UTF-8 too
        ze.set_name_raw(decode_utf8(&file_name), file_name.clone());
        // LFH offset,
        ze.set_local_header_offset(
            i64::from(u32_le(&cfh, off)) + self.first_local_file_header_offset,
        );
        let cd_extra_data = read_range(&mut self.archive, extra_len)?;
        if cd_extra_data.len() < extra_len {
            return Err(eof());
        }
        ze.set_central_directory_extra(&cd_extra_data);
        self.set_sizes_and_offset_from_zip64_extra(&mut ze)?;
        self.sanity_check_lfh_offset(&ze)?;
        let comment = read_range(&mut self.archive, comment_len)?;
        if comment.len() < comment_len {
            return Err(eof());
        }
        ze.set_comment(decode_utf8(&comment));
        self.entries.push(ze);
        if !has_utf8_flag {
            // useUnicodeExtraFields
            self.no_utf8_flag
                .push((self.entries.len() - 1, file_name, comment));
        }
        Ok(())
    }

    /// `setSizesAndOffsetFromZip64Extra(entry)`.
    fn set_sizes_and_offset_from_zip64_extra(
        &mut self,
        entry: &mut ZipArchiveEntry,
    ) -> io::Result<()> {
        let has_uncompressed_size = entry.get_size() == ZIP64_MAGIC;
        let has_compressed_size = entry.get_compressed_size() == ZIP64_MAGIC;
        let has_relative_header_offset = entry.get_local_header_offset() == ZIP64_MAGIC;
        let has_disk_start = entry.get_disk_number_start() == ZIP64_MAGIC_SHORT;
        let size = entry.get_size();
        let compressed_size = entry.get_compressed_size();
        let z64 = match entry.get_extra_field_mut(ZIP64_HEADER_ID) {
            None => return Ok(()),
            Some(ExtraField::Zip64(z64)) => z64,
            Some(_) => {
                return Err(zip_exception(
                    "archive contains unparseable zip64 extra field",
                ));
            }
        };
        z64.reparse_central(
            has_uncompressed_size,
            has_compressed_size,
            has_relative_header_offset,
            has_disk_start,
        )
        .map_err(zip_exception)?;
        let mut new_size = None;
        let mut new_compressed_size = None;
        if has_uncompressed_size {
            let s = z64.size.unwrap_or(0);
            if s < 0 {
                return Err(io::Error::other("broken archive, entry with negative size"));
            }
            new_size = Some(s);
        } else if has_compressed_size {
            z64.size = Some(size);
        }
        if has_compressed_size {
            let s = z64.compressed_size.unwrap_or(0);
            if s < 0 {
                return Err(io::Error::other(
                    "broken archive, entry with negative compressed size",
                ));
            }
            new_compressed_size = Some(s);
        } else if has_uncompressed_size {
            z64.compressed_size = Some(compressed_size);
        }
        let new_offset =
            has_relative_header_offset.then(|| z64.relative_header_offset.unwrap_or(0));
        let new_disk = has_disk_start.then(|| i64::from(z64.disk_start.unwrap_or(0)));
        if let Some(s) = new_size {
            entry.set_size(s);
        }
        if let Some(s) = new_compressed_size {
            entry.set_compressed_size(s);
        }
        if let Some(o) = new_offset {
            entry.set_local_header_offset(o);
        }
        if let Some(d) = new_disk {
            entry.set_disk_number_start(d);
        }
        Ok(())
    }

    /// `sanityCheckLFHOffset(entry)`.
    fn sanity_check_lfh_offset(&self, entry: &ZipArchiveEntry) -> io::Result<()> {
        if entry.get_disk_number_start() < 0 {
            return Err(io::Error::other(
                "broken archive, entry with negative disk number",
            ));
        }
        if entry.get_local_header_offset() < 0 {
            return Err(io::Error::other(
                "broken archive, entry with negative local file header offset",
            ));
        }
        if entry.get_local_header_offset() > self.central_directory_start_offset {
            return Err(io::Error::other(format!(
                "local file header for {} starts after central directory",
                entry.get_name()
            )));
        }
        Ok(())
    }

    /// `resolveLocalFileHeaderData(entriesWithoutUTF8Flag)`.
    fn resolve_local_file_header_data(&mut self) -> io::Result<()> {
        let no_utf8_flag = std::mem::take(&mut self.no_utf8_flag);
        let mut no_utf8 = no_utf8_flag.into_iter().peekable();
        for i in 0..self.entries.len() {
            let mut ze = std::mem::take(&mut self.entries[i]);
            let result = self.resolve_entry(&mut ze);
            if result.is_ok()
                && let Some((_, name, comment)) = no_utf8.next_if(|(j, _, _)| *j == i)
            {
                extra::set_name_and_comment_from_extra_fields(&mut ze, &name, Some(&comment));
            }
            self.entries[i] = ze;
            result?;
        }
        Ok(())
    }

    fn resolve_entry(&mut self, ze: &mut ZipArchiveEntry) -> io::Result<()> {
        let (file_name_len, extra_field_len) = self.set_data_offset(ze)?;
        self.skip_bytes(file_name_len)?;
        let local_extra_data = read_range(&mut self.archive, extra_field_len as usize)?;
        if local_extra_data.len() < extra_field_len as usize {
            return Err(eof());
        }
        ze.set_extra(&local_extra_data);
        Ok(())
    }

    /// `setDataOffset(entry)`: the data starts after the local header's
    /// name and extra field.
    fn set_data_offset(&mut self, entry: &mut ZipArchiveEntry) -> io::Result<(i64, i64)> {
        let offset = entry.get_local_header_offset();
        self.set_position_signed(offset + LFH_OFFSET_FOR_FILENAME_LENGTH)?;
        let mut word = [0u8; 4];
        self.read_exact(&mut word)?;
        let file_name_len = i64::from(u16_le(&word, 0));
        let extra_field_len = i64::from(u16_le(&word, 2));
        entry.set_data_offset(
            offset + LFH_OFFSET_FOR_FILENAME_LENGTH + 2 + 2 + file_name_len + extra_field_len,
        );
        if entry.get_data_offset() + entry.get_compressed_size()
            > self.central_directory_start_offset
        {
            return Err(io::Error::other(format!(
                "data for {} overlaps with central directory.",
                entry.get_name()
            )));
        }
        Ok((file_name_len, extra_field_len))
    }

    /// `startsWithLocalFileHeader()`.
    fn starts_with_local_file_header(&mut self) -> io::Result<bool> {
        self.set_position_signed(self.first_local_file_header_offset)?;
        Ok(self.read_word()? == LFH_SIG)
    }
}

/// `ZipFile.toPlatform(versionMadeBy)`.
pub(crate) fn to_platform(version_made_by: u16) -> u16 {
    (version_made_by >> 8) & 0x0F
}
