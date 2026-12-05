// SPDX-License-Identifier: Apache-2.0

//! `ZipArchiveInputStream`: an archive read in stream order, from the
//! local file headers.

use std::io::{self, Cursor, Read};

use super::entry::{NameSource, SIZE_UNKNOWN, ZipArchiveEntry};
use super::extra::{self, ExtraField, ZIP64_HEADER_ID};
use super::inflater::Inflater;
use super::zip_file::{MIN_EOCD_SIZE, to_platform};
use super::{
    AED_SIG, CFH_SIG, DD_SIG, DEFLATED, EOCD_SIG, Feature, GeneralPurposeBit, LFH_SIG,
    SINGLE_SEGMENT_SPLIT_MARKER, STORED, ZIP64_MAGIC, can_handle_entry_data,
    check_requested_features, i64_le, method, not_ported, u16_le, u32_le, unsupported,
    unsupported_method, zip_exception,
};
use crate::utils::{decode_utf8, eof, read_fully, read_range};

/// `ZipArchiveOutputStream.BUFFER_SIZE`.
const BUFFER_SIZE: usize = 512;
/// `ZipArchiveInputStream.PREAMBLE_GARBAGE_MAX_SIZE`.
const PREAMBLE_GARBAGE_MAX_SIZE: usize = 4096;
const LFH_LEN: usize = 30;
const CFH_LEN: i64 = 46;
const TWO_EXP_32: i64 = ZIP64_MAGIC + 1;
const USE_ZIPFILE_INSTEAD_OF_STREAM_DISCLAIMER: &str = " while reading a stored entry using data \
     descriptor. Either the archive is broken or it cannot be read using ZipArchiveInputStream \
     and you must use ZipFile. A common cause for this is a ZIP archive containing a ZIP archive. \
     See https://commons.apache.org/proper/commons-compress/zip.html#ZipArchiveInputStream_vs_ZipFile";
const APK_SIGNING_BLOCK_MAGIC: &[u8; 16] = b"APK Sig Block 42";

/// `java.io.PushbackInputStream` with a 512-byte buffer.
struct PushbackInputStream<R: Read> {
    inner: R,
    buf: Box<[u8; BUFFER_SIZE]>,
    pos: usize,
}

impl<R: Read> PushbackInputStream<R> {
    /// `read(b, off, len)`: pushed-back bytes first, then one read of the
    /// input for the rest; 0 only at the end (`-1`).
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        if b.is_empty() {
            return Ok(0);
        }
        let avail = (BUFFER_SIZE - self.pos).min(b.len());
        b[..avail].copy_from_slice(&self.buf[self.pos..self.pos + avail]);
        self.pos += avail;
        if avail < b.len() {
            let n = loop {
                match self.inner.read(&mut b[avail..]) {
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    other => break other?,
                }
            };
            return Ok(avail + n);
        }
        Ok(avail)
    }

    fn read_byte(&mut self) -> io::Result<Option<u8>> {
        let mut one = [0u8; 1];
        Ok((self.read(&mut one)? == 1).then_some(one[0]))
    }

    /// `unread(b, off, len)`.
    fn unread(&mut self, b: &[u8]) -> io::Result<()> {
        if b.len() > self.pos {
            return Err(io::Error::other("Push back buffer is full"));
        }
        self.pos -= b.len();
        self.buf[self.pos..self.pos + b.len()].copy_from_slice(b);
        Ok(())
    }
}

impl<R: Read> Read for PushbackInputStream<R> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        PushbackInputStream::read(self, b)
    }
}

/// `ZipArchiveInputStream.CurrentEntry`.
struct CurrentEntry {
    entry: ZipArchiveEntry,
    has_data_descriptor: bool,
    uses_zip64: bool,
    bytes_read: i64,
    bytes_read_from_stream: i64,
}

/// `ZipArchiveInputStream(in, "UTF8", useUnicodeExtraFields,
/// allowStoredEntriesWithDataDescriptor, skipSplitSig)`: the entries of
/// an archive read from its local headers, in stream order, without the
/// central directory. [`Read`] reads the current entry's data. Stored and
/// deflated data is read; the other methods commons-compress supports are
/// not ported yet (an error when read).
pub struct ZipArchiveInputStream<R: Read> {
    input: PushbackInputStream<R>,
    use_unicode_extra_fields: bool,
    allow_stored_entries_with_data_descriptor: bool,
    skip_split_sig: bool,
    inf: Inflater,
    /// `buf`, a `ByteBuffer`: the array, its position and limit
    buf: Box<[u8; BUFFER_SIZE]>,
    buf_position: usize,
    buf_limit: usize,
    current: Option<CurrentEntry>,
    closed: bool,
    hit_central_directory: bool,
    last_stored_entry: Option<Cursor<Vec<u8>>>,
    uncompressed_count: i64,
    lfh_buf: [u8; LFH_LEN],
    entries_read: i64,
    /// `ArchiveInputStream.getBytesRead()`
    bytes_read: i64,
}

impl<R: Read> ZipArchiveInputStream<R> {
    /// `new ZipArchiveInputStream(input, "UTF8", useUnicodeExtraFields,
    /// allowStoredEntriesWithDataDescriptor)`.
    pub fn new(
        input: R,
        use_unicode_extra_fields: bool,
        allow_stored_entries_with_data_descriptor: bool,
    ) -> Self {
        Self::with_skip_split_sig(
            input,
            use_unicode_extra_fields,
            allow_stored_entries_with_data_descriptor,
            false,
        )
    }

    /// The five-argument constructor.
    pub fn with_skip_split_sig(
        input: R,
        use_unicode_extra_fields: bool,
        allow_stored_entries_with_data_descriptor: bool,
        skip_split_sig: bool,
    ) -> Self {
        ZipArchiveInputStream {
            input: PushbackInputStream {
                inner: input,
                buf: Box::new([0u8; BUFFER_SIZE]),
                pos: BUFFER_SIZE,
            },
            use_unicode_extra_fields,
            allow_stored_entries_with_data_descriptor,
            skip_split_sig,
            inf: Inflater::new(),
            buf: Box::new([0u8; BUFFER_SIZE]),
            buf_position: 0,
            buf_limit: 0,
            current: None,
            closed: false,
            hit_central_directory: false,
            last_stored_entry: None,
            uncompressed_count: 0,
            lfh_buf: [0u8; LFH_LEN],
            entries_read: 0,
            bytes_read: 0,
        }
    }

    /// `getBytesRead()`: bytes consumed from the input so far.
    pub fn get_bytes_read(&self) -> i64 {
        self.bytes_read
    }

    fn count(&mut self, n: usize) {
        self.bytes_read += n as i64;
    }

    /// `canReadEntryData(entry)`.
    pub fn can_read_entry_data(&self, ze: &ZipArchiveEntry) -> bool {
        can_handle_entry_data(ze)
            && self.supports_data_descriptor_for(ze)
            && self.supports_compressed_size_for(ze)
    }

    /// `close()`.
    pub fn close(&mut self) {
        self.closed = true;
    }

    fn closed_error() -> io::Error {
        io::Error::other("The stream is closed")
    }

    /// `getNextEntry()`: the next entry, `None` at the central directory
    /// or the end of the input.
    pub fn get_next_entry(&mut self) -> io::Result<Option<ZipArchiveEntry>> {
        self.uncompressed_count = 0;
        let mut first_entry = true;
        if self.closed || self.hit_central_directory {
            return Ok(None);
        }
        if self.current.is_some() {
            self.close_entry()?;
            first_entry = false;
        }
        let current_header_offset = self.bytes_read;
        let header = if first_entry {
            match self.read_first_local_file_header() {
                Ok(true) => Ok(()),
                Ok(false) => {
                    self.hit_central_directory = true;
                    self.skip_remainder_of_archive()?;
                    return Ok(None);
                }
                Err(e) => Err(e),
            }
        } else {
            let mut lfh = self.lfh_buf;
            let r = self.read_fully(&mut lfh, 0);
            self.lfh_buf = lfh;
            r
        };
        match header {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof && is_plain_eof(&e) => {
                return Ok(None);
            }
            Err(e) => return Err(e),
        }
        let lfh_buf = self.lfh_buf;
        let sig = u32_le(&lfh_buf, 0);
        if sig != LFH_SIG {
            if sig == CFH_SIG || sig == AED_SIG || self.is_apk_signing_block(&lfh_buf)? {
                self.hit_central_directory = true;
                self.skip_remainder_of_archive()?;
                return Ok(None);
            }
            return Err(zip_exception(format!(
                "Unexpected record signature: 0x{sig:x}"
            )));
        }
        let mut off = 4;
        let mut entry = ZipArchiveEntry::new("");
        let version_made_by = u16_le(&lfh_buf, off);
        off += 2;
        entry.set_platform(to_platform(version_made_by));
        let gp_flag = GeneralPurposeBit::parse(&lfh_buf, off);
        let has_utf8_flag = gp_flag.uses_utf8_for_names();
        let has_data_descriptor = gp_flag.uses_data_descriptor();
        entry.set_general_purpose_bit(gp_flag);
        off += 2;
        entry.set_method(i32::from(u16_le(&lfh_buf, off)));
        off += 2;
        entry.set_dos_time(u32_le(&lfh_buf, off));
        off += 4;
        let mut size = None;
        let mut c_size = None;
        if !has_data_descriptor {
            entry.set_crc(i64::from(u32_le(&lfh_buf, off)));
            off += 4;
            c_size = Some(u32_le(&lfh_buf, off));
            off += 4;
            size = Some(u32_le(&lfh_buf, off));
            off += 4;
        } else {
            off += 3 * 4;
        }
        let file_name_len = usize::from(u16_le(&lfh_buf, off));
        off += 2;
        let extra_len = usize::from(u16_le(&lfh_buf, off));
        let file_name = self.read_range(file_name_len)?;
        entry.set_name_raw(decode_utf8(&file_name), file_name.clone());
        if has_utf8_flag {
            entry.set_name_source(NameSource::NameWithEfsFlag);
        }
        let extra_data = self.read_range(extra_len)?;
        entry.set_extra(&extra_data);
        if !has_utf8_flag && self.use_unicode_extra_fields {
            extra::set_name_and_comment_from_extra_fields(&mut entry, &file_name, None);
        }
        self.current = Some(CurrentEntry {
            entry,
            has_data_descriptor,
            uses_zip64: false,
            bytes_read: 0,
            bytes_read_from_stream: 0,
        });
        self.process_zip64_extra(size, c_size)?;
        let data_offset = self.bytes_read;
        let current = self.current.as_mut().expect("set above");
        current.entry.set_local_header_offset(current_header_offset);
        current.entry.set_data_offset(data_offset);
        self.entries_read += 1;
        Ok(Some(current.entry.clone()))
    }

    /// `processZip64Extra(size, cSize)`.
    fn process_zip64_extra(&mut self, size: Option<u32>, c_size: Option<u32>) -> io::Result<()> {
        let current = self.current.as_mut().expect("an entry is open");
        let z64 = match current.entry.get_extra_field(ZIP64_HEADER_ID) {
            None => None,
            Some(ExtraField::Zip64(z)) => Some(z.clone()),
            Some(_) => {
                return Err(zip_exception(
                    "archive contains unparseable zip64 extra field",
                ));
            }
        };
        current.uses_zip64 = z64.is_some();
        if current.has_data_descriptor {
            return Ok(());
        }
        let magic = ZIP64_MAGIC as u32;
        if let Some(z64) = z64.filter(|_| c_size == Some(magic) || size == Some(magic)) {
            let (Some(cs), Some(s)) = (z64.compressed_size, z64.size) else {
                return Err(zip_exception(
                    "archive contains corrupted zip64 extra field",
                ));
            };
            if cs < 0 {
                return Err(zip_exception(
                    "broken archive, entry with negative compressed size",
                ));
            }
            current.entry.set_compressed_size(cs);
            if s < 0 {
                return Err(zip_exception("broken archive, entry with negative size"));
            }
            current.entry.set_size(s);
        } else if let (Some(cs), Some(s)) = (c_size, size) {
            current.entry.set_compressed_size(i64::from(cs));
            current.entry.set_size(i64::from(s));
        }
        Ok(())
    }

    /// `readFirstLocalFileHeader()`: skips up to 4 KiB of preamble to the
    /// first local header (or split marker); `false` at an end of
    /// central directory record (an empty archive).
    fn read_first_local_file_header(&mut self) -> io::Result<bool> {
        // Math.min(LFH_LEN, MIN_EOCD_SIZE)
        let mut header = [0u8; 22];
        self.read_fully(&mut header, 0)?;
        let len = header.len();
        let found = (|| -> io::Result<bool> {
            let mut i = 0usize;
            loop {
                let mut j = 0usize;
                while i <= PREAMBLE_GARBAGE_MAX_SIZE - 4 && j <= len - 4 {
                    let sig = u32_le(&header, j);
                    if sig == LFH_SIG || sig == SINGLE_SEGMENT_SPLIT_MARKER || sig == DD_SIG {
                        header.copy_within(j.., 0);
                        self.read_fully(&mut header, len - j)?;
                        return Ok(true);
                    }
                    if sig == EOCD_SIG {
                        self.pushback(&header[j..])?;
                        return Ok(false);
                    }
                    j += 1;
                    i += 1;
                }
                if i >= PREAMBLE_GARBAGE_MAX_SIZE - 4 {
                    return Err(zip_exception(format!(
                        "Cannot find zip signature within the first {PREAMBLE_GARBAGE_MAX_SIZE} bytes"
                    )));
                }
                header.copy_within(len - 3.., 0);
                self.read_fully(&mut header, 3)?;
            }
        })();
        match found {
            Ok(true) => {}
            Ok(false) => return Ok(false),
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => {
                return Err(zip_exception("Cannot find zip signature within the file"));
            }
            Err(e) => return Err(e),
        }
        self.lfh_buf[..len].copy_from_slice(&header);
        let mut lfh = self.lfh_buf;
        let rest = self.read_fully(&mut lfh, len);
        self.lfh_buf = lfh;
        match rest {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => {
                return Err(zip_exception("Cannot find zip signature within the file"));
            }
            Err(e) => return Err(e),
        }
        let sig = u32_le(&self.lfh_buf, 0);
        if !self.skip_split_sig && sig == DD_SIG {
            return Err(unsupported(Feature::Splitting, None));
        }
        if sig == SINGLE_SEGMENT_SPLIT_MARKER || sig == DD_SIG {
            self.lfh_buf.copy_within(4.., 0);
            let mut lfh = self.lfh_buf;
            let r = self.read_fully(&mut lfh, LFH_LEN - 4);
            self.lfh_buf = lfh;
            r?;
        }
        Ok(true)
    }

    /// `isApkSigningBlock(suspectLocalFileHeader)`: what follows an APK's
    /// entries. Reads past the header to look.
    fn is_apk_signing_block(&mut self, suspect: &[u8; LFH_LEN]) -> io::Result<bool> {
        let len = u64::from_le_bytes(suspect[..8].try_into().expect("8 bytes")) as i128;
        let to_skip = len + (8 - LFH_LEN as i128 - APK_SIGNING_BLOCK_MAGIC.len() as i128);
        let mut magic = [0u8; 16];
        let read = (|| -> io::Result<()> {
            if to_skip < 0 {
                let off = LFH_LEN as i128 + to_skip;
                if off < 8 {
                    return Err(eof());
                }
                let off = off as usize;
                let bytes_in_buffer = (-to_skip) as usize;
                let n = bytes_in_buffer.min(magic.len());
                magic[..n].copy_from_slice(&suspect[off..off + n]);
                if bytes_in_buffer < magic.len() {
                    self.read_fully(&mut magic, bytes_in_buffer)?;
                }
            } else {
                let mut remaining = to_skip;
                while remaining > i64::MAX as i128 {
                    self.real_skip(i64::MAX)?;
                    remaining -= i64::MAX as i128;
                }
                self.real_skip(remaining as i64)?;
                self.read_fully(&mut magic, 0)?;
            }
            Ok(())
        })();
        match read {
            Ok(()) => Ok(&magic == APK_SIGNING_BLOCK_MAGIC),
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// `closeEntry()`: skips the rest of the current entry and reads its
    /// data descriptor.
    fn close_entry(&mut self) -> io::Result<()> {
        if self.closed {
            return Err(Self::closed_error());
        }
        if self.current.is_none() {
            return Ok(());
        }
        if self.current_entry_has_outstanding_bytes() {
            self.drain_current_entry_data()?;
        } else {
            self.skip(i64::MAX)?;
            let current = self.current.as_ref().expect("an entry is open");
            let in_b = if current.entry.get_method() == DEFLATED {
                self.get_bytes_inflated()
            } else {
                current.bytes_read
            };
            // (int) (bytesReadFromStream - inB)
            let diff = (current.bytes_read_from_stream - in_b) as i32;
            if diff > 0 {
                let diff = diff as usize;
                let start = self.buf_limit as i64 - diff as i64;
                if start < 0 {
                    return Err(io::Error::other(format!(
                        "Negative offset {start} into buffer"
                    )));
                }
                let bytes = self.buf[start as usize..start as usize + diff].to_vec();
                self.pushback(&bytes)?;
                self.current.as_mut().expect("open").bytes_read_from_stream -= diff as i64;
            }
            if self.current_entry_has_outstanding_bytes() {
                self.drain_current_entry_data()?;
            }
        }
        if self.last_stored_entry.is_none()
            && self.current.as_ref().is_some_and(|c| c.has_data_descriptor)
        {
            self.read_data_descriptor()?;
        }
        self.inf.reset();
        self.buf_position = 0;
        self.buf_limit = 0;
        self.current = None;
        self.last_stored_entry = None;
        Ok(())
    }

    fn current_entry_has_outstanding_bytes(&self) -> bool {
        let c = self.current.as_ref().expect("an entry is open");
        c.bytes_read_from_stream <= c.entry.get_compressed_size() && !c.has_data_descriptor
    }

    /// `drainCurrentEntryData()`: reads the rest of the compressed bytes.
    fn drain_current_entry_data(&mut self) -> io::Result<()> {
        let c = self.current.as_ref().expect("an entry is open");
        let mut remaining = c.entry.get_compressed_size() - c.bytes_read_from_stream;
        while remaining > 0 {
            let want = (BUFFER_SIZE as i64).min(remaining) as usize;
            let n = self.input.read(&mut self.buf[..want])?;
            if n == 0 {
                let name = self.current.as_ref().expect("open").entry.get_name();
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    format!("Truncated ZIP entry: {}", super::entry::sanitize(name)),
                ));
            }
            self.count(n);
            remaining -= n as i64;
        }
        Ok(())
    }

    fn get_bytes_inflated(&self) -> i64 {
        let mut in_b = self.inf.get_bytes_read() as i64;
        let from_stream = self
            .current
            .as_ref()
            .map_or(0, |c| c.bytes_read_from_stream);
        if from_stream >= TWO_EXP_32 {
            while in_b + TWO_EXP_32 <= from_stream {
                in_b += TWO_EXP_32;
            }
        }
        in_b
    }

    /// `fill()`: the next input for the inflater; -1 at the end.
    fn fill(&mut self) -> io::Result<i64> {
        if self.closed {
            return Err(Self::closed_error());
        }
        let length = self.input.read(&mut self.buf[..])?;
        if length > 0 {
            self.buf_limit = length;
            self.count(length);
            self.inf.set_input(&self.buf[..length]);
            return Ok(length as i64);
        }
        Ok(-1)
    }

    /// `findEocdRecord()`.
    fn find_eocd_record(&mut self) -> io::Result<bool> {
        let sig = EOCD_SIG.to_le_bytes();
        let mut current_byte: Option<u8> = None;
        let mut skip_read_call = false;
        loop {
            if !skip_read_call {
                current_byte = self.read_one_byte()?;
                if current_byte.is_none() {
                    break;
                }
            }
            skip_read_call = false;
            if current_byte != Some(sig[0]) {
                continue;
            }
            current_byte = self.read_one_byte()?;
            if current_byte != Some(sig[1]) {
                if current_byte.is_none() {
                    break;
                }
                skip_read_call = current_byte == Some(sig[0]);
                continue;
            }
            current_byte = self.read_one_byte()?;
            if current_byte != Some(sig[2]) {
                if current_byte.is_none() {
                    break;
                }
                skip_read_call = current_byte == Some(sig[0]);
                continue;
            }
            current_byte = self.read_one_byte()?;
            if current_byte.is_none() {
                break;
            }
            if current_byte == Some(sig[3]) {
                return Ok(true);
            }
            skip_read_call = current_byte == Some(sig[0]);
        }
        Ok(false)
    }

    fn read_one_byte(&mut self) -> io::Result<Option<u8>> {
        let b = self.input.read_byte()?;
        if b.is_some() {
            self.count(1);
        }
        Ok(b)
    }

    /// `pushback(buf, offset, length)`.
    fn pushback(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.input.unread(bytes)?;
        // pushedBackBytes(length)
        self.bytes_read -= bytes.len() as i64;
        Ok(())
    }

    /// `readFully(b, off)`: an `EOFException` if the input ends first.
    fn read_fully(&mut self, b: &mut [u8], off: usize) -> io::Result<()> {
        let len = b.len() - off;
        let count = read_fully(&mut self.input, &mut b[off..])?;
        self.count(count);
        if count < len { Err(eof()) } else { Ok(()) }
    }

    fn read_range(&mut self, len: usize) -> io::Result<Vec<u8>> {
        let ret = read_range(&mut self.input, len)?;
        self.count(ret.len());
        if ret.len() < len {
            return Err(eof());
        }
        Ok(ret)
    }

    /// `readDataDescriptor()`: the CRC, then 4- or 8-byte sizes (8 when
    /// what follows the 4-byte ones is not a header signature).
    fn read_data_descriptor(&mut self) -> io::Result<()> {
        let mut word = [0u8; 4];
        self.read_fully(&mut word, 0)?;
        let mut val = u32::from_le_bytes(word);
        if val == DD_SIG {
            self.read_fully(&mut word, 0)?;
            val = u32::from_le_bytes(word);
        }
        let mut two_dword = [0u8; 16];
        self.read_fully(&mut two_dword, 0)?;
        let potential_sig = u32_le(&two_dword, 8);
        let current = self.current.as_mut().expect("an entry is open");
        current.entry.set_crc(i64::from(val));
        if potential_sig == CFH_SIG || potential_sig == LFH_SIG {
            current
                .entry
                .set_compressed_size(i64::from(u32_le(&two_dword, 0)));
            current.entry.set_size(i64::from(u32_le(&two_dword, 4)));
            self.pushback(&two_dword[8..16])?;
        } else {
            let compressed = i64_le(&two_dword, 0);
            if compressed < 0 {
                return Err(zip_exception(
                    "broken archive, entry with negative compressed size",
                ));
            }
            current.entry.set_compressed_size(compressed);
            let size = i64_le(&two_dword, 8);
            if size < 0 {
                return Err(zip_exception("broken archive, entry with negative size"));
            }
            current.entry.set_size(size);
        }
        Ok(())
    }

    /// One Java `read(buffer, offset, length)`: may give 0 bytes before
    /// the end (an inflater step with no output); `-1` is `Ok(None)`.
    fn read_java(&mut self, buffer: &mut [u8]) -> io::Result<Option<usize>> {
        if buffer.is_empty() {
            return Ok(Some(0));
        }
        if self.closed {
            return Err(Self::closed_error());
        }
        let Some(current) = self.current.as_ref() else {
            return Ok(None);
        };
        let entry = &current.entry;
        check_requested_features(entry)?;
        if !self.supports_data_descriptor_for(entry) {
            return Err(unsupported(Feature::DataDescriptor, Some(entry)));
        }
        if !self.supports_compressed_size_for(entry) {
            return Err(unsupported(Feature::UnknownCompressedSize, Some(entry)));
        }
        let m = entry.get_method();
        let read = if m == STORED {
            self.read_stored(buffer)?
        } else if m == DEFLATED {
            self.read_deflated(buffer)?
        } else if m == method::UNSHRINKING
            || m == method::IMPLODING
            || m == method::ENHANCED_DEFLATED
            || m == method::BZIP2
            || method::is_zstd(m)
            || m == method::XZ
        {
            return Err(not_ported(entry));
        } else {
            return Err(unsupported_method(entry));
        };
        if let Some(n) = read {
            self.uncompressed_count += n as i64;
        }
        Ok(read)
    }

    fn read_stored(&mut self, buffer: &mut [u8]) -> io::Result<Option<usize>> {
        let current = self.current.as_ref().expect("an entry is open");
        if current.has_data_descriptor {
            if self.last_stored_entry.is_none() {
                self.read_stored_entry()?;
            }
            let n = self
                .last_stored_entry
                .as_mut()
                .expect("read above")
                .read(buffer)?;
            return Ok((n > 0).then_some(n));
        }
        let csize = current.entry.get_size();
        if current.bytes_read >= csize {
            return Ok(None);
        }
        if self.buf_position >= self.buf_limit {
            self.buf_position = 0;
            let l = self.input.read(&mut self.buf[..])?;
            if l == 0 {
                self.buf_limit = 0;
                return Err(io::Error::other("Truncated ZIP file"));
            }
            self.buf_limit = l;
            self.count(l);
            self.current.as_mut().expect("open").bytes_read_from_stream += l as i64;
        }
        let current = self.current.as_mut().expect("open");
        let mut to_read = (self.buf_limit - self.buf_position).min(buffer.len());
        if ((csize - current.bytes_read) as i128) < to_read as i128 {
            to_read = (csize - current.bytes_read) as usize;
        }
        buffer[..to_read]
            .copy_from_slice(&self.buf[self.buf_position..self.buf_position + to_read]);
        self.buf_position += to_read;
        current.bytes_read += to_read as i64;
        Ok(Some(to_read))
    }

    fn read_deflated(&mut self, buffer: &mut [u8]) -> io::Result<Option<usize>> {
        let read = self.read_from_inflater(buffer)?;
        match read {
            Some(n) if n > 0 => Ok(Some(n)),
            _ => {
                if self.inf.finished() {
                    return Ok(None);
                }
                if self.inf.needs_dictionary() {
                    return Err(zip_exception(
                        "This archive needs a preset dictionary which is not supported by \
                         Commons Compress.",
                    ));
                }
                if read.is_none() {
                    return Err(io::Error::other("Truncated ZIP file"));
                }
                Ok(Some(0))
            }
        }
    }

    fn read_from_inflater(&mut self, buffer: &mut [u8]) -> io::Result<Option<usize>> {
        let mut read;
        loop {
            if self.inf.needs_input() {
                let l = self.fill()?;
                if l > 0 {
                    let limit = self.buf_limit as i64;
                    self.current.as_mut().expect("open").bytes_read_from_stream += limit;
                } else if l == -1 {
                    return Ok(None);
                } else {
                    return Ok(Some(0));
                }
            }
            read = self.inf.inflate(buffer).map_err(|e| zip_exception(e.0))?;
            if !(read == 0 && self.inf.needs_input()) {
                break;
            }
        }
        Ok(Some(read))
    }

    /// `readStoredEntry()`: a stored entry with a data descriptor is read
    /// whole, up to the next signature, and checked against the sizes the
    /// descriptor gives.
    fn read_stored_entry(&mut self) -> io::Result<()> {
        let mut bos: Vec<u8> = Vec::new();
        let mut off = 0usize;
        let mut done = false;
        let current = self.current.as_ref().expect("an entry is open");
        let dd_len = if current.uses_zip64 { 4 + 2 * 8 } else { 3 * 4 };
        while !done {
            let r = self.input.read(&mut self.buf[off..BUFFER_SIZE])?;
            if r == 0 {
                return Err(io::Error::other("Truncated ZIP file"));
            }
            if r + off < 4 {
                off += r;
                continue;
            }
            done = self.buffer_contains_signature(&mut bos, off, r, dd_len)?;
            if !done {
                off = self.cache_bytes_read(&mut bos, off, r, dd_len);
            }
        }
        let entry = &self.current.as_ref().expect("open").entry;
        if entry.get_compressed_size() != entry.get_size() {
            return Err(zip_exception(format!(
                "compressed and uncompressed size don't match{USE_ZIPFILE_INSTEAD_OF_STREAM_DISCLAIMER}"
            )));
        }
        if bos.len() as i64 != entry.get_size() {
            return Err(zip_exception(format!(
                "actual and claimed size don't match{USE_ZIPFILE_INSTEAD_OF_STREAM_DISCLAIMER}"
            )));
        }
        self.last_stored_entry = Some(Cursor::new(bos));
        Ok(())
    }

    /// `bufferContainsSignature(bos, offset, lastRead, expectedDDLen)`.
    fn buffer_contains_signature(
        &mut self,
        bos: &mut Vec<u8>,
        offset: usize,
        last_read: usize,
        expected_dd_len: usize,
    ) -> io::Result<bool> {
        let lfh = LFH_SIG.to_le_bytes();
        let cfh = CFH_SIG.to_le_bytes();
        let dd = DD_SIG.to_le_bytes();
        let mut done = false;
        let end = (offset + last_read) as i64 - 4;
        let mut i = 0usize;
        while !done && (i as i64) < end {
            let b = &self.buf;
            if b[i] == lfh[0] && b[i + 1] == lfh[1] {
                let mut expect_dd_pos = i as i64;
                if i >= expected_dd_len && b[i + 2] == lfh[2] && b[i + 3] == lfh[3]
                    || b[i + 2] == cfh[2] && b[i + 3] == cfh[3]
                {
                    expect_dd_pos = i as i64 - expected_dd_len as i64;
                    done = true;
                } else if b[i + 2] == dd[2] && b[i + 3] == dd[3] {
                    done = true;
                }
                if done {
                    if expect_dd_pos < 0 {
                        return Err(io::Error::other(format!(
                            "Negative offset {expect_dd_pos} into buffer"
                        )));
                    }
                    let pos = expect_dd_pos as usize;
                    let rest = self.buf[pos..offset + last_read].to_vec();
                    self.pushback(&rest)?;
                    bos.extend_from_slice(&self.buf[..pos]);
                    self.read_data_descriptor()?;
                }
            }
            i += 1;
        }
        Ok(done)
    }

    /// `cacheBytesRead(bos, offset, lastRead, expectedDDLen)`: keeps the
    /// last bytes, where a signature may start, at the buffer's front.
    fn cache_bytes_read(
        &mut self,
        bos: &mut Vec<u8>,
        offset: usize,
        last_read: usize,
        expected_dd_len: usize,
    ) -> usize {
        let cacheable = (offset + last_read) as i64 - expected_dd_len as i64 - 3;
        if cacheable > 0 {
            let cacheable = cacheable as usize;
            bos.extend_from_slice(&self.buf[..cacheable]);
            self.buf
                .copy_within(cacheable..cacheable + expected_dd_len + 3, 0);
            expected_dd_len + 3
        } else {
            offset + last_read
        }
    }

    /// `realSkip(value)`: reads and drops up to `value` bytes of input.
    fn real_skip(&mut self, value: i64) -> io::Result<()> {
        if value < 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "negative skip"));
        }
        let mut skip_buf = [0u8; 1024];
        let mut skipped: i64 = 0;
        while skipped < value {
            let rem = value - skipped;
            let want = (skip_buf.len() as i64).min(rem) as usize;
            let x = self.input.read(&mut skip_buf[..want])?;
            if x == 0 {
                return Ok(());
            }
            self.count(x);
            skipped += x as i64;
        }
        Ok(())
    }

    /// `skip(value)`: reads and drops up to `value` bytes of the current
    /// entry's data.
    pub fn skip(&mut self, value: i64) -> io::Result<i64> {
        if value < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Negative skip value",
            ));
        }
        let mut skip_buf = [0u8; 1024];
        let mut skipped: i64 = 0;
        while skipped < value {
            let rem = value - skipped;
            let want = (skip_buf.len() as i64).min(rem) as usize;
            match self.read_java(&mut skip_buf[..want])? {
                None => return Ok(skipped),
                Some(x) => skipped += x as i64,
            }
        }
        Ok(skipped)
    }

    /// `skipRemainderOfArchive()`: past the central directory and the end
    /// record, so the input is left after the archive.
    fn skip_remainder_of_archive(&mut self) -> io::Result<()> {
        if self.entries_read > 0 {
            self.real_skip(self.entries_read * CFH_LEN - LFH_LEN as i64)?;
        }
        if self.find_eocd_record()? {
            self.real_skip(MIN_EOCD_SIZE as i64 - 4 - 2)?;
            let mut short = [0u8; 2];
            self.read_fully(&mut short, 0)?;
            let comment_len = u16::from_le_bytes(short);
            self.real_skip(i64::from(comment_len))?;
            return Ok(());
        }
        Err(io::Error::other("Truncated ZIP file"))
    }

    fn supports_compressed_size_for(&self, entry: &ZipArchiveEntry) -> bool {
        let m = entry.get_method();
        entry.get_compressed_size() != SIZE_UNKNOWN
            || m == DEFLATED
            || m == method::ENHANCED_DEFLATED
            || entry.get_general_purpose_bit().uses_data_descriptor()
                && self.allow_stored_entries_with_data_descriptor
                && m == STORED
            || method::is_zstd(m)
            || m == method::XZ
    }

    fn supports_data_descriptor_for(&self, entry: &ZipArchiveEntry) -> bool {
        let m = entry.get_method();
        !entry.get_general_purpose_bit().uses_data_descriptor()
            || self.allow_stored_entries_with_data_descriptor && m == STORED
            || m == DEFLATED
            || m == method::ENHANCED_DEFLATED
            || method::is_zstd(m)
            || m == method::XZ
    }
}

/// An `EOFException` of a short read (not a `ZipException` made from
/// one).
fn is_plain_eof(e: &io::Error) -> bool {
    e.get_ref().is_none()
}

impl<R: Read> Read for ZipArchiveInputStream<R> {
    /// The current entry's data; 0 at its end (or with no entry).
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            match self.read_java(buffer)? {
                None => return Ok(0),
                Some(0) if !buffer.is_empty() => continue,
                Some(n) => return Ok(n),
            }
        }
    }
}
