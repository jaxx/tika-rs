// SPDX-License-Identifier: Apache-2.0

//! `org.apache.commons.compress.archivers.cpio.CpioArchiveInputStream`:
//! the new ASCII (with and without CRC), old ASCII and old binary formats.

use std::io::{self, Read};

use super::ar::parse_long;
use super::{ArchiveEntry, ArchiveInputStream, decode_name, names};
use crate::utils::{eof, read_fully, read_range};

const MAGIC_NEW: &[u8] = b"070701";
const MAGIC_NEW_CRC: &[u8] = b"070702";
const MAGIC_OLD_ASCII: &[u8] = b"070707";
const MAGIC_OLD_BINARY: i64 = 0o70707;
const CPIO_TRAILER: &str = "TRAILER!!!";
const BLOCK_SIZE: i64 = 512;
const S_IFMT: i64 = 0o170000;
const C_ISDIR: i64 = 0o040000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    New,
    NewCrc,
    OldAscii,
    OldBinary,
}

impl Format {
    /// `(headerSize, alignmentBoundary)`.
    fn layout(self) -> (i64, i64) {
        match self {
            Format::New | Format::NewCrc => (110, 4),
            Format::OldAscii => (76, 0),
            Format::OldBinary => (26, 2),
        }
    }
}

#[derive(Debug, Clone)]
struct Entry {
    format: Format,
    name: String,
    mode: i64,
    size: i64,
    mtime: i64,
    chksum: i64,
}

impl Entry {
    /// `getDataPadCount()`.
    fn data_pad_count(&self) -> i64 {
        let (_, boundary) = self.format.layout();
        if boundary == 0 {
            return 0;
        }
        let remain = self.size % boundary;
        if remain > 0 { boundary - remain } else { 0 }
    }

    /// `getHeaderPadCount(nameSize)`.
    fn header_pad_count(&self, name_size: i64) -> i64 {
        let (header_size, boundary) = self.format.layout();
        if boundary == 0 {
            return 0;
        }
        // Name has terminating null
        let size = header_size + 1 + name_size;
        let remain = size % boundary;
        if remain > 0 { boundary - remain } else { 0 }
    }
}

/// `CpioUtil.byteArray2long(number, swapHalfWord)`.
fn byte_array_to_long(number: &[u8], swap_half_word: bool) -> i64 {
    let mut tmp = number.to_vec();
    if !swap_half_word {
        for pair in tmp.chunks_mut(2) {
            pair.swap(0, 1);
        }
    }
    tmp.iter().fold(0i64, |acc, &b| (acc << 8) | i64::from(b))
}

/// `CpioArchiveInputStream(in, encoding)`; `None` is US-ASCII.
pub struct CpioArchiveInputStream<R> {
    input: R,
    encoding: String,
    entry: Option<Entry>,
    entry_bytes_read: i64,
    entry_eof: bool,
    crc: i64,
    bytes_read: i64,
}

impl<R> std::fmt::Debug for CpioArchiveInputStream<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CpioArchiveInputStream")
            .field("bytes_read", &self.bytes_read)
            .finish_non_exhaustive()
    }
}

impl<R: Read> CpioArchiveInputStream<R> {
    pub fn new(input: R, encoding: Option<&str>) -> Self {
        CpioArchiveInputStream {
            input,
            encoding: encoding.unwrap_or("US-ASCII").to_string(),
            entry: None,
            entry_bytes_read: 0,
            entry_eof: false,
            crc: 0,
            bytes_read: 0,
        }
    }

    fn read_exact_counted(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let count = read_fully(&mut self.input, b)?;
        self.bytes_read += count as i64;
        if count < b.len() {
            return Err(eof());
        }
        Ok(count)
    }

    fn read_range_counted(&mut self, len: usize) -> io::Result<Vec<u8>> {
        let b = read_range(&mut self.input, len)?;
        self.bytes_read += b.len() as i64;
        if b.len() < len {
            return Err(eof());
        }
        Ok(b)
    }

    fn read_ascii_long(&mut self, length: usize, radix: u32) -> io::Result<i64> {
        let tmp = self.read_range_counted(length)?;
        let s: String = tmp
            .iter()
            .map(|&b| if b < 0x80 { char::from(b) } else { '\u{FFFD}' })
            .collect();
        parse_long(&s, radix)
            .ok_or_else(|| io::Error::other(format!("Unable to parse '{s}' as a number")))
    }

    fn read_binary_long(&mut self, length: usize, swap_half_word: bool) -> io::Result<i64> {
        let tmp = self.read_range_counted(length)?;
        Ok(byte_array_to_long(&tmp, swap_half_word))
    }

    fn read_c_string(&mut self, length: i64) -> io::Result<String> {
        let len = usize::try_from(length - 1)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "Negative name length"))?;
        let tmp = self.read_range_counted(len)?;
        let mut nul = [0u8; 1];
        if read_fully(&mut self.input, &mut nul)? == 0 {
            return Err(eof());
        }
        // the terminating NUL is read past the count, as Java does
        decode_name(&tmp, Some(&self.encoding))
    }

    /// `skip(int)`: the pad bytes.
    fn skip_pad(&mut self, length: i64) -> io::Result<i64> {
        if length > 0 {
            let mut buf = vec![0u8; length as usize];
            Ok(self.read_exact_counted(&mut buf)? as i64)
        } else {
            Ok(0)
        }
    }

    fn mode_check(mode: i64, name: &str, at: i64, binary: bool) -> io::Result<()> {
        if mode & S_IFMT == 0 && name != CPIO_TRAILER {
            let sep = if binary { "" } else { " " };
            return Err(io::Error::other(format!(
                "Mode 0 only allowed in the trailer. Found entry: {}{sep}Occurred at byte: {at}",
                sanitize(name)
            )));
        }
        Ok(())
    }

    fn read_new_entry(&mut self, has_crc: bool) -> io::Result<Entry> {
        let format = if has_crc { Format::NewCrc } else { Format::New };
        let _inode = self.read_ascii_long(8, 16)?;
        let mode = self.read_ascii_long(8, 16)?;
        let _uid = self.read_ascii_long(8, 16)?;
        let _gid = self.read_ascii_long(8, 16)?;
        let _nlink = self.read_ascii_long(8, 16)?;
        let mtime = self.read_ascii_long(8, 16)?;
        let size = self.read_ascii_long(8, 16)?;
        if size < 0 {
            return Err(io::Error::other("Found illegal entry with negative length"));
        }
        for _ in 0..4 {
            // devmajor, devminor, rdevmajor, rdevminor
            self.read_ascii_long(8, 16)?;
        }
        let namesize = self.read_ascii_long(8, 16)?;
        if namesize < 0 {
            return Err(io::Error::other(
                "Found illegal entry with negative name length",
            ));
        }
        let chksum = self.read_ascii_long(8, 16)?;
        let name = self.read_c_string(namesize)?;
        if mode & S_IFMT == 0 && name != CPIO_TRAILER {
            return Err(io::Error::other(format!(
                "Mode 0 only allowed in the trailer. Found entry name: {} Occurred at byte: {}",
                sanitize(&name),
                self.bytes_read
            )));
        }
        let entry = Entry {
            format,
            name,
            mode,
            size,
            mtime,
            chksum,
        };
        let header_pad_count = entry.header_pad_count(namesize - 1);
        if self.skip_pad(header_pad_count)? != header_pad_count {
            return Err(io::Error::other("Header pad count mismatch."));
        }
        Ok(entry)
    }

    fn read_old_ascii_entry(&mut self) -> io::Result<Entry> {
        let _dev = self.read_ascii_long(6, 8)?;
        let _inode = self.read_ascii_long(6, 8)?;
        let mode = self.read_ascii_long(6, 8)?;
        let _uid = self.read_ascii_long(6, 8)?;
        let _gid = self.read_ascii_long(6, 8)?;
        let _nlink = self.read_ascii_long(6, 8)?;
        let _rdev = self.read_ascii_long(6, 8)?;
        let mtime = self.read_ascii_long(11, 8)?;
        let namesize = self.read_ascii_long(6, 8)?;
        if namesize < 0 {
            return Err(io::Error::other(
                "Found illegal entry with negative name length",
            ));
        }
        let size = self.read_ascii_long(11, 8)?;
        if size < 0 {
            return Err(io::Error::other("Found illegal entry with negative length"));
        }
        let name = self.read_c_string(namesize)?;
        Self::mode_check(mode, &name, self.bytes_read, false)?;
        Ok(Entry {
            format: Format::OldAscii,
            name,
            mode,
            size,
            mtime,
            chksum: 0,
        })
    }

    fn read_old_binary_entry(&mut self, swap_half_word: bool) -> io::Result<Entry> {
        let _dev = self.read_binary_long(2, swap_half_word)?;
        let _inode = self.read_binary_long(2, swap_half_word)?;
        let mode = self.read_binary_long(2, swap_half_word)?;
        let _uid = self.read_binary_long(2, swap_half_word)?;
        let _gid = self.read_binary_long(2, swap_half_word)?;
        let _nlink = self.read_binary_long(2, swap_half_word)?;
        let _rdev = self.read_binary_long(2, swap_half_word)?;
        let mtime = self.read_binary_long(4, swap_half_word)?;
        let namesize = self.read_binary_long(2, swap_half_word)?;
        let size = self.read_binary_long(4, swap_half_word)?;
        let name = self.read_c_string(namesize)?;
        Self::mode_check(mode, &name, self.bytes_read, true)?;
        let entry = Entry {
            format: Format::OldBinary,
            name,
            mode,
            size,
            mtime,
            chksum: 0,
        };
        let header_pad_count = entry.header_pad_count(namesize - 1);
        if self.skip_pad(header_pad_count)? != header_pad_count {
            return Err(io::Error::other("Header pad count mismatch."));
        }
        Ok(entry)
    }

    /// `closeEntry()`: read to the end of the entry.
    fn close_entry(&mut self) -> io::Result<()> {
        io::copy(self, &mut io::sink())?;
        Ok(())
    }

    /// `skipRemainderOfLastBlock()`: Java skips through `skip(long)`, which
    /// reads entry data; at the trailer that is at its end, so nothing is
    /// skipped.
    fn skip_remainder_of_last_block(&mut self) {
        let _read_from_last_block = self.bytes_read % BLOCK_SIZE;
    }

    /// `getNextCPIOEntry()`.
    fn get_next_cpio_entry(&mut self) -> io::Result<Option<ArchiveEntry>> {
        if self.entry.is_some() {
            self.close_entry()?;
        }
        let mut buffer2 = [0u8; 2];
        self.read_exact_counted(&mut buffer2)?;
        let entry = if byte_array_to_long(&buffer2, false) == MAGIC_OLD_BINARY {
            self.read_old_binary_entry(false)?
        } else if byte_array_to_long(&buffer2, true) == MAGIC_OLD_BINARY {
            self.read_old_binary_entry(true)?
        } else {
            let mut buffer6 = [0u8; 6];
            buffer6[..2].copy_from_slice(&buffer2);
            self.read_exact_counted(&mut buffer6[2..])?;
            match &buffer6[..] {
                MAGIC_NEW => self.read_new_entry(false)?,
                MAGIC_NEW_CRC => self.read_new_entry(true)?,
                MAGIC_OLD_ASCII => self.read_old_ascii_entry()?,
                other => {
                    let magic: String = other
                        .iter()
                        .map(|&b| if b < 0x80 { char::from(b) } else { '\u{FFFD}' })
                        .collect();
                    return Err(io::Error::other(format!(
                        "Unknown magic [{magic}]. Occurred at byte: {}",
                        self.bytes_read
                    )));
                }
            }
        };
        self.entry_bytes_read = 0;
        self.entry_eof = false;
        self.crc = 0;
        let is_trailer = entry.name == CPIO_TRAILER;
        let out = ArchiveEntry::new(
            entry.name.clone(),
            entry.size,
            // new Date(1000 * getTime())
            Some(entry.mtime.wrapping_mul(1000)),
            entry.mode & S_IFMT == C_ISDIR,
        );
        self.entry = Some(entry);
        if is_trailer {
            self.entry_eof = true;
            self.skip_remainder_of_last_block();
            return Ok(None);
        }
        Ok(Some(out))
    }
}

/// `ArchiveUtils.sanitize(s)`: control and unprintable characters as `?`,
/// cut to 255 characters.
fn sanitize(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out: String = chars
        .iter()
        .take(255)
        .map(|&c| {
            // ISO control characters and the Specials block
            if c.is_control() || ('\u{FFF0}'..='\u{FFFF}').contains(&c) {
                '?'
            } else {
                c
            }
        })
        .collect();
    if chars.len() > 255 {
        out.truncate(out.len() - out.chars().rev().take(3).map(char::len_utf8).sum::<usize>());
        out.push_str("...");
    }
    out
}

impl<R: Read> Read for CpioArchiveInputStream<R> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        if b.is_empty() {
            return Ok(0);
        }
        let Some(entry) = self.entry.clone() else {
            return Ok(0);
        };
        if self.entry_eof {
            return Ok(0);
        }
        if self.entry_bytes_read == entry.size {
            let data_pad_count = entry.data_pad_count();
            if self.skip_pad(data_pad_count)? != data_pad_count {
                return Err(io::Error::other("Data pad count missmatch."));
            }
            self.entry_eof = true;
            if entry.format == Format::NewCrc && self.crc != entry.chksum {
                return Err(io::Error::other(format!(
                    "CRC Error. Occurred at byte: {}",
                    self.bytes_read
                )));
            }
            // EOF for this entry
            return Ok(0);
        }
        let tmplength = (b.len() as i64).min(entry.size - self.entry_bytes_read);
        if tmplength < 0 {
            return Ok(0);
        }
        let tmplength = tmplength as usize;
        let tmpread = self.read_exact_counted(&mut b[..tmplength])?;
        if entry.format == Format::NewCrc {
            for &byte in &b[..tmpread] {
                self.crc = (self.crc + i64::from(byte)) & 0xFFFF_FFFF;
            }
        }
        self.entry_bytes_read += tmpread as i64;
        Ok(tmpread)
    }
}

impl<R: Read + Send> ArchiveInputStream for CpioArchiveInputStream<R> {
    fn get_next_entry(&mut self) -> io::Result<Option<ArchiveEntry>> {
        self.get_next_cpio_entry()
    }

    fn name(&self) -> &'static str {
        names::CPIO
    }
}
