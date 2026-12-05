// SPDX-License-Identifier: Apache-2.0

//! `org.apache.commons.compress.archivers.ar.ArArchiveInputStream`: Unix
//! `ar` archives, with GNU (`//` string table, `/<offset>`) and BSD
//! (`#1/<len>`) long names.

use std::io::{self, Read};

use super::{ArchiveEntry, ArchiveInputStream, names};
use crate::utils::{read_fully, read_range};

const NAME_LEN: usize = 16;
const LAST_MODIFIED_OFFSET: usize = NAME_LEN;
const LAST_MODIFIED_LEN: usize = 12;
const USER_ID_OFFSET: usize = LAST_MODIFIED_OFFSET + LAST_MODIFIED_LEN;
const USER_ID_LEN: usize = 6;
const GROUP_ID_OFFSET: usize = USER_ID_OFFSET + USER_ID_LEN;
const GROUP_ID_LEN: usize = 6;
const FILE_MODE_OFFSET: usize = GROUP_ID_OFFSET + GROUP_ID_LEN;
const FILE_MODE_LEN: usize = 8;
const LENGTH_OFFSET: usize = FILE_MODE_OFFSET + FILE_MODE_LEN;
const LENGTH_LEN: usize = 10;
const META_DATA_LEN: usize = LENGTH_OFFSET + LENGTH_LEN;
const HEADER: &[u8] = b"!<arch>\n";
const TRAILER: &[u8] = b"`\n";
const BSD_LONGNAME_PREFIX: &str = "#1/";
const GNU_STRING_TABLE_NAME: &str = "//";

/// `ArchiveUtils.toAsciiString`: each byte as a char (US-ASCII decoding
/// replaces the rest with U+FFFD).
fn ascii(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| if b < 0x80 { char::from(b) } else { '\u{FFFD}' })
        .collect()
}

/// Java `String.trim()`: strips chars up to U+0020 at both ends.
fn java_trim(s: &str) -> &str {
    s.trim_matches(|c: char| c <= ' ')
}

/// `ParsingUtils.parseLongValue(s, radix)` (`Long.parseLong`): an optional
/// sign then digits; anything else is a `NumberFormatException`.
pub(crate) fn parse_long(s: &str, radix: u32) -> Option<i64> {
    let digits = s.strip_prefix('+').unwrap_or(s);
    if digits.is_empty() || digits == "-" {
        return None;
    }
    i64::from_str_radix(digits, radix).ok()
}

fn number_format(message: &str) -> io::Error {
    io::Error::other(message.to_string())
}

/// `ArArchiveInputStream(in)`.
pub struct ArArchiveInputStream<R> {
    input: R,
    offset: i64,
    current: Option<(i64, i64)>,
    namebuffer: Option<Vec<u8>>,
    entry_offset: i64,
}

impl<R> std::fmt::Debug for ArArchiveInputStream<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ArArchiveInputStream")
            .field("offset", &self.offset)
            .finish_non_exhaustive()
    }
}

impl<R: Read> ArArchiveInputStream<R> {
    pub fn new(input: R) -> Self {
        ArArchiveInputStream {
            input,
            offset: 0,
            current: None,
            namebuffer: None,
            entry_offset: -1,
        }
    }

    fn track(&mut self, read: usize) {
        self.offset += read as i64;
    }

    /// `getBSDLongName`.
    fn get_bsd_long_name(&mut self, bsd_long_name: &str) -> io::Result<String> {
        let name_len: usize = bsd_long_name[BSD_LONGNAME_PREFIX.len()..]
            .parse()
            .map_err(|_| number_format("Invalid BSD long name length"))?;
        let name = read_range(&mut self.input, name_len)?;
        self.track(name.len());
        if name.len() != name_len {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                bsd_long_name.to_string(),
            ));
        }
        Ok(ascii(&name))
    }

    /// `getExtendedName(offset)`: a name in the GNU string table.
    fn get_extended_name(&self, offset: usize) -> io::Result<String> {
        let Some(namebuffer) = &self.namebuffer else {
            return Err(io::Error::other(
                "Cannot process GNU long file name as no // record was found",
            ));
        };
        let mut i = offset;
        while i < namebuffer.len() {
            if namebuffer[i] == b'\n' || namebuffer[i] == 0 {
                if i == 0 {
                    break;
                }
                if namebuffer[i - 1] == b'/' {
                    // drop trailing /
                    i -= 1;
                }
                if i > offset {
                    return Ok(ascii(&namebuffer[offset..i]));
                }
                break;
            }
            i += 1;
        }
        Err(io::Error::other(format!("Failed to read entry: {offset}")))
    }

    /// `getNextArEntry()`.
    fn get_next_ar_entry(&mut self) -> io::Result<Option<ArchiveEntry>> {
        if let Some((entry_offset, length)) = self.current.take() {
            let entry_end = entry_offset + length;
            let skip = (entry_end - self.offset).max(0) as u64;
            let skipped = io::copy(&mut (&mut self.input).take(skip), &mut io::sink())?;
            self.track(skipped as usize);
        }
        if self.offset == 0 {
            let realized = read_range(&mut self.input, HEADER.len())?;
            self.track(realized.len());
            if realized.len() != HEADER.len() {
                return Err(io::Error::other(format!(
                    "Failed to read header. Occurred at byte: {}",
                    self.offset
                )));
            }
            if realized != HEADER {
                return Err(io::Error::other(format!(
                    "Invalid header {}",
                    ascii(&realized)
                )));
            }
        }
        if self.offset % 2 != 0 {
            let mut b = [0u8; 1];
            if read_fully(&mut self.input, &mut b)? == 0 {
                return Ok(None);
            }
            self.track(1);
        }
        let mut meta_data = [0u8; META_DATA_LEN];
        let read = read_fully(&mut self.input, &mut meta_data)?;
        self.track(read);
        if read == 0 {
            return Ok(None);
        }
        if read < META_DATA_LEN {
            return Err(io::Error::other("Truncated ar archive"));
        }
        let realized = read_range(&mut self.input, TRAILER.len())?;
        self.track(realized.len());
        if realized.len() != TRAILER.len() {
            return Err(io::Error::other(format!(
                "Failed to read entry trailer. Occurred at byte: {}",
                self.offset
            )));
        }
        if realized != TRAILER {
            return Err(io::Error::other(format!(
                "Invalid entry trailer. not read the content? Occurred at byte: {}",
                self.offset
            )));
        }
        self.entry_offset = self.offset;
        let field = |offset: usize, len: usize| ascii(&meta_data[offset..offset + len]);
        let mut temp = java_trim(&field(0, NAME_LEN)).to_string();
        if temp == GNU_STRING_TABLE_NAME {
            // GNU extended file names entry
            let bufflen: usize = java_trim(&field(LENGTH_OFFSET, LENGTH_LEN))
                .parse()
                .map_err(|_| {
                    number_format(
                        "Broken archive, unable to parse GNU string table length field as a \
                         number",
                    )
                })?;
            let namebuffer = read_range(&mut self.input, bufflen)?;
            self.track(namebuffer.len());
            if namebuffer.len() != bufflen {
                return Err(io::Error::other(format!(
                    "Failed to read complete // record: expected={bufflen} read={}",
                    namebuffer.len()
                )));
            }
            self.namebuffer = Some(namebuffer);
            self.current = Some((self.entry_offset, bufflen as i64));
            return self.get_next_ar_entry();
        }
        let mut len =
            parse_long(java_trim(&field(LENGTH_OFFSET, LENGTH_LEN)), 10).ok_or_else(|| {
                number_format("Broken archive, unable to parse ar_size field as a number")
            })?;
        if let Some(stripped) = temp.strip_suffix('/') {
            // GNU terminator
            temp = stripped.to_string();
        } else if is_gnu_long_name(&temp) {
            let off: usize = temp[1..]
                .parse()
                .map_err(|_| number_format("Invalid GNU long name offset"))?;
            temp = self.get_extended_name(off)?;
        } else if is_bsd_long_name(&temp) {
            temp = self.get_bsd_long_name(&temp)?;
            let name_len = temp.chars().count() as i64;
            len -= name_len;
            self.entry_offset += name_len;
        }
        if len < 0 {
            return Err(io::Error::other("broken archive, entry with negative size"));
        }
        let int_field = |offset: usize, len: usize, radix: u32, blank_is_zero: bool| {
            let s = field(offset, len);
            let s = java_trim(&s);
            if s.is_empty() && blank_is_zero {
                return Some(0);
            }
            parse_long(s, radix).filter(|v| i32::try_from(*v).is_ok())
        };
        let parsed = (
            int_field(USER_ID_OFFSET, USER_ID_LEN, 10, true),
            int_field(GROUP_ID_OFFSET, GROUP_ID_LEN, 10, true),
            int_field(FILE_MODE_OFFSET, FILE_MODE_LEN, 8, false),
            parse_long(
                java_trim(&field(LAST_MODIFIED_OFFSET, LAST_MODIFIED_LEN)),
                10,
            ),
        );
        let (Some(_), Some(_), Some(_), Some(last_modified)) = parsed else {
            return Err(number_format(
                "Broken archive, unable to parse entry metadata fields as numbers",
            ));
        };
        self.current = Some((self.entry_offset, len));
        Ok(Some(ArchiveEntry::new(
            temp,
            len,
            // new Date(1000 * getLastModified())
            Some(last_modified.wrapping_mul(1000)),
            false,
        )))
    }
}

/// `^/\d+`.
fn is_gnu_long_name(name: &str) -> bool {
    name.strip_prefix('/')
        .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
}

/// `^#1/\d+`.
fn is_bsd_long_name(name: &str) -> bool {
    name.strip_prefix(BSD_LONGNAME_PREFIX)
        .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
}

impl<R: Read> Read for ArArchiveInputStream<R> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        if b.is_empty() {
            return Ok(0);
        }
        let Some((entry_offset, length)) = self.current else {
            return Err(io::Error::other("No current ar entry"));
        };
        let entry_end = entry_offset + length;
        if self.offset >= entry_end {
            return Ok(0);
        }
        let to_read = (b.len() as i64).min(entry_end - self.offset) as usize;
        let ret = self.input.read(&mut b[..to_read])?;
        self.track(ret);
        Ok(ret)
    }
}

impl<R: Read + Send> ArchiveInputStream for ArArchiveInputStream<R> {
    fn get_next_entry(&mut self) -> io::Result<Option<ArchiveEntry>> {
        self.get_next_ar_entry()
    }

    fn name(&self) -> &'static str {
        names::AR
    }
}
