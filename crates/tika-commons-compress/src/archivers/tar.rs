// SPDX-License-Identifier: Apache-2.0

//! `org.apache.commons.compress.archivers.tar`: the signature check and
//! the header parse `ArchiveStreamFactory.detect` runs over a tar stream
//! of one 512-byte record (`TarArchiveInputStream.matches`,
//! `getNextEntry`, `TarArchiveEntry`'s header parse and `TarUtils`).

use std::io::{self, Read};

use crate::utils::{decode_utf8, match_ascii_buffer, read_fully, read_range};

const NAMELEN: usize = 100;
const MODELEN: usize = 8;
const UIDLEN: usize = 8;
const GIDLEN: usize = 8;
const CHKSUMLEN: usize = 8;
const CHKSUM_OFFSET: usize = 148;
const SIZELEN: usize = 12;
const MAGIC_OFFSET: usize = 257;
const MAGICLEN: usize = 6;
const VERSION_OFFSET: usize = 263;
const VERSIONLEN: usize = 2;
const MODTIMELEN: usize = 12;
const UNAMELEN: usize = 32;
const GNAMELEN: usize = 32;
const DEVLEN: usize = 8;
const PREFIXLEN: usize = 155;
const ATIMELEN_GNU: usize = 12;
const CTIMELEN_GNU: usize = 12;
const OFFSETLEN_GNU: usize = 12;
const LONGNAMESLEN_GNU: usize = 4;
const PAD2LEN_GNU: usize = 1;
const SPARSELEN_GNU: usize = 96;
const ISEXTENDEDLEN_GNU: usize = 1;
const REALSIZELEN_GNU: usize = 12;
const SPARSE_OFFSET_LEN: usize = 12;
const SPARSE_NUMBYTES_LEN: usize = 12;
const SPARSE_HEADERS_IN_OLDGNU_HEADER: usize = 4;
const LF_OFFSET: usize = 156;
const PREFIXLEN_XSTAR: usize = 131;
const XSTAR_PREFIX_OFFSET: usize = 345;
const XSTAR_ATIME_OFFSET: usize = 476;
const ATIMELEN_XSTAR: usize = 12;
const XSTAR_CTIME_OFFSET: usize = 488;
const CTIMELEN_XSTAR: usize = 12;
const XSTAR_MULTIVOLUME_OFFSET: usize = 464;
const XSTAR_MAGIC_OFFSET: usize = 508;

const LF_CHR: u8 = b'3';
const LF_BLK: u8 = b'4';
const LF_DIR: u8 = b'5';
const LF_GNUTYPE_LONGLINK: u8 = b'K';
const LF_GNUTYPE_LONGNAME: u8 = b'L';
const LF_GNUTYPE_SPARSE: u8 = b'S';
const LF_PAX_EXTENDED_HEADER_LC: u8 = b'x';
const LF_PAX_EXTENDED_HEADER_UC: u8 = b'X';
const LF_PAX_GLOBAL_EXTENDED_HEADER: u8 = b'g';
const LF_MULTIVOLUME: u8 = b'M';

const MAGIC_POSIX: &[u8] = b"ustar\0";
const VERSION_POSIX: &[u8] = b"00";
const MAGIC_GNU: &[u8] = b"ustar ";
const VERSION_GNU_SPACE: &[u8] = b" \0";
const VERSION_GNU_ZERO: &[u8] = b"0\0";
const MAGIC_ANT: &[u8] = b"ustar\0";
const VERSION_ANT: &[u8] = b"\0\0";
const VERSION_AIX: &[u8] = b"0 ";
const MAGIC_XSTAR: &[u8] = b"tar\0";

/// `TarArchiveInputStream.matches(signature, length)`: a POSIX, AIX, GNU
/// or Ant magic and version.
pub fn matches(signature: &[u8], length: usize) -> bool {
    if length < VERSION_OFFSET + VERSIONLEN {
        return false;
    }
    let magic = |m: &[u8]| match_ascii_buffer(m, signature, MAGIC_OFFSET);
    let version = |v: &[u8]| match_ascii_buffer(v, signature, VERSION_OFFSET);
    if magic(MAGIC_POSIX) && version(VERSION_POSIX) {
        return true;
    }
    // IBM AIX tar.h: "This field is terminated with a space only."
    if magic(MAGIC_POSIX) && version(VERSION_AIX) {
        return true;
    }
    if magic(MAGIC_GNU) && (version(VERSION_GNU_SPACE) || version(VERSION_GNU_ZERO)) {
        return true;
    }
    // COMPRESS-107 - recognize Ant tar files
    magic(MAGIC_ANT) && version(VERSION_ANT)
}

/// A `TarArchiveEntry`: the header fields `detect` and `PackageParser`
/// look at.
#[derive(Debug, Clone)]
pub struct TarArchiveEntry {
    name: String,
    link_name: String,
    /// `getLastModifiedDate().getTime()`
    m_time_millis: i64,
    pax_gnu_sparse: bool,
    pax_gnu_1x_sparse: bool,
    star_sparse: bool,
    user_name: String,
    group_name: String,
    link_flag: u8,
    check_sum_ok: bool,
    size: i64,
    is_extended: bool,
    real_size: i64,
    /// `(offset, numbytes)` of the old GNU sparse headers
    sparse_headers: Vec<(i64, i64)>,
}

/// The exception a header parse throws (`IOException` or the
/// `IllegalArgumentException` the `TarUtils` parsers throw).
#[derive(Debug)]
pub(crate) struct Corrupt;

impl TarArchiveEntry {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn user_name(&self) -> &str {
        &self.user_name
    }

    pub fn group_name(&self) -> &str {
        &self.group_name
    }

    pub fn is_check_sum_ok(&self) -> bool {
        self.check_sum_ok
    }

    pub fn get_size(&self) -> i64 {
        self.size
    }

    /// `isDirectory()` (no file behind the entry).
    pub fn is_directory(&self) -> bool {
        if self.link_flag == LF_DIR {
            return true;
        }
        !self.is_pax_header() && !self.is_global_pax_header() && self.name.ends_with('/')
    }

    fn is_pax_header(&self) -> bool {
        self.link_flag == LF_PAX_EXTENDED_HEADER_LC || self.link_flag == LF_PAX_EXTENDED_HEADER_UC
    }

    fn is_global_pax_header(&self) -> bool {
        self.link_flag == LF_PAX_GLOBAL_EXTENDED_HEADER
    }

    fn is_gnu_long_link_entry(&self) -> bool {
        self.link_flag == LF_GNUTYPE_LONGLINK
    }

    fn is_gnu_long_name_entry(&self) -> bool {
        self.link_flag == LF_GNUTYPE_LONGNAME
    }

    /// `getRealSize()`: a sparse file's expanded size, else the size.
    pub fn get_real_size(&self) -> i64 {
        if !self.is_sparse() {
            return self.size;
        }
        self.real_size
    }

    /// `isSparse()`: old GNU, PAX GNU or star sparse.
    pub fn is_sparse(&self) -> bool {
        self.is_old_gnu_sparse() || self.pax_gnu_sparse || self.star_sparse
    }

    /// `getLastModifiedDate().getTime()`.
    pub fn get_last_modified_millis(&self) -> i64 {
        self.m_time_millis
    }

    /// `getLinkName()`.
    pub fn link_name(&self) -> &str {
        &self.link_name
    }

    fn is_old_gnu_sparse(&self) -> bool {
        self.link_flag == LF_GNUTYPE_SPARSE
    }

    /// `TarArchiveEntry(globalPaxHeaders = {}, header, UTF-8, lenient =
    /// false)`: `parseUstarHeaderBlock`.
    fn parse(header: &[u8; 512]) -> Result<Self, Corrupt> {
        Self::parse_with(header, None, None)
    }

    /// `TarArchiveEntry(globalPaxHeaders, header, encoding, lenient =
    /// false)`; `archtype` is the global `SCHILY.archtype` header.
    pub(crate) fn parse_with(
        header: &[u8; 512],
        encoding: Option<&str>,
        archtype: Option<&str>,
    ) -> Result<Self, Corrupt> {
        let parse_name = |buffer: &[u8], offset: usize, length: usize| {
            parse_name_encoded(buffer, offset, length, encoding)
        };
        let mut offset = 0;
        // parseTarHeaderBlock
        let mut name = parse_name(header, offset, NAMELEN)?;
        offset += NAMELEN;
        let _mode = parse_octal_or_binary(header, offset, MODELEN)?;
        offset += MODELEN;
        let _user_id = parse_octal_or_binary(header, offset, UIDLEN)?;
        offset += UIDLEN;
        let _group_id = parse_octal_or_binary(header, offset, GIDLEN)?;
        offset += GIDLEN;
        let size = parse_octal_or_binary(header, offset, SIZELEN)?;
        if size < 0 {
            // "broken archive, entry with negative size"
            return Err(Corrupt);
        }
        offset += SIZELEN;
        let m_time = parse_octal_or_binary(header, offset, MODTIMELEN)?;
        offset += MODTIMELEN;
        let check_sum_ok = verify_check_sum(header)?;
        offset += CHKSUMLEN;
        let link_flag = header[offset];
        offset += 1;
        let link_name = parse_name(header, offset, NAMELEN)?;
        // parseUstarHeaderBlock
        offset += NAMELEN;
        // magic and version: TarUtils.parseName without an encoding
        offset += MAGICLEN + VERSIONLEN;
        let user_name = parse_name(header, offset, UNAMELEN)?;
        offset += UNAMELEN;
        let group_name = parse_name(header, offset, GNAMELEN)?;
        offset += GNAMELEN;
        if link_flag == LF_CHR || link_flag == LF_BLK {
            let _dev_major = parse_octal_or_binary(header, offset, DEVLEN)?;
            offset += DEVLEN;
            let _dev_minor = parse_octal_or_binary(header, offset, DEVLEN)?;
            offset += DEVLEN;
        } else {
            offset += 2 * DEVLEN;
        }
        let mut entry = TarArchiveEntry {
            name: String::new(),
            link_name,
            // FileTimes.fromUnixTime(seconds), as a Date
            m_time_millis: m_time.saturating_mul(1000),
            pax_gnu_sparse: false,
            pax_gnu_1x_sparse: false,
            star_sparse: false,
            user_name,
            group_name,
            link_flag,
            check_sum_ok,
            size,
            is_extended: false,
            real_size: 0,
            sparse_headers: Vec::new(),
        };
        match evaluate_type(header, archtype) {
            Format::OldGnu => {
                let _a_time = parse_octal_or_binary(header, offset, ATIMELEN_GNU)?;
                offset += ATIMELEN_GNU;
                let _c_time = parse_octal_or_binary(header, offset, CTIMELEN_GNU)?;
                offset += CTIMELEN_GNU;
                offset += OFFSETLEN_GNU + LONGNAMESLEN_GNU + PAD2LEN_GNU;
                entry.sparse_headers =
                    read_sparse_structs(header, offset, SPARSE_HEADERS_IN_OLDGNU_HEADER)?;
                offset += SPARSELEN_GNU;
                entry.is_extended = header[offset] == 1;
                offset += ISEXTENDEDLEN_GNU;
                entry.real_size = parse_octal(header, offset, REALSIZELEN_GNU)?;
            }
            Format::Xstar => {
                let xstar_prefix = parse_name(header, offset, PREFIXLEN_XSTAR)?;
                offset += PREFIXLEN_XSTAR;
                if !xstar_prefix.is_empty() {
                    name = format!("{xstar_prefix}/{name}");
                }
                let _a_time = parse_octal_or_binary(header, offset, ATIMELEN_XSTAR)?;
                offset += ATIMELEN_XSTAR;
                let _c_time = parse_octal_or_binary(header, offset, CTIMELEN_XSTAR)?;
            }
            Format::Posix => {
                let prefix = parse_name(header, offset, PREFIXLEN)?;
                entry.name = name;
                // SunOS tar -E does not add / to directory names, so fix up to be consistent
                if entry.is_directory() && !entry.name.ends_with('/') {
                    entry.name.push('/');
                }
                if !prefix.is_empty() {
                    entry.name = format!("{prefix}/{}", entry.name);
                }
                return Ok(entry);
            }
        }
        entry.name = name;
        Ok(entry)
    }

    /// `getOrderedSparseHeaders()`: the non-empty blocks by offset, checked.
    fn ordered_sparse_headers(&self) -> Result<Vec<(i64, i64)>, Corrupt> {
        let mut ordered: Vec<(i64, i64)> = self
            .sparse_headers
            .iter()
            .copied()
            .filter(|&(offset, numbytes)| offset > 0 || numbytes > 0)
            .collect();
        ordered.sort_by_key(|&(offset, _)| offset);
        for (i, &(offset, numbytes)) in ordered.iter().enumerate() {
            if let Some(&(next, _)) = ordered.get(i + 1)
                && offset.wrapping_add(numbytes) > next
            {
                // "Sparse blocks ... overlap each other."
                return Err(Corrupt);
            }
            if offset.wrapping_add(numbytes) < 0 {
                // "Offset and numbytes for sparse block ... too large."
                return Err(Corrupt);
            }
        }
        if let Some(&(offset, numbytes)) = ordered.last()
            && offset + numbytes > self.get_real_size()
        {
            // "Sparse block extends beyond real size of the entry"
            return Err(Corrupt);
        }
        Ok(ordered)
    }

    /// `getOrderedSparseHeaders()` with its checks, as
    /// `buildSparseInputStreams` calls it.
    fn check_sparse_headers(&self) -> Result<(), Corrupt> {
        let ordered = self.ordered_sparse_headers()?;
        // buildSparseInputStreams: a block may not start before the last ended
        let mut end = 0i64;
        for &(offset, numbytes) in &ordered {
            if offset - end < 0 {
                return Err(Corrupt);
            }
            end = offset + numbytes;
        }
        Ok(())
    }
}

enum Format {
    OldGnu,
    Posix,
    Xstar,
}

/// `evaluateType(globalPaxHeaders = {}, header)` (a header with neither
/// magic is parsed as POSIX).
fn evaluate_type(header: &[u8; 512], archtype: Option<&str>) -> Format {
    if match_ascii_buffer(MAGIC_GNU, header, MAGIC_OFFSET) {
        return Format::OldGnu;
    }
    if match_ascii_buffer(MAGIC_POSIX, header, MAGIC_OFFSET) && is_xstar(header, archtype) {
        return Format::Xstar;
    }
    Format::Posix
}

/// `isXstar(globalPaxHeaders = {}, header)`.
fn is_xstar(header: &[u8; 512], archtype: Option<&str>) -> bool {
    // Check if this is XSTAR
    if match_ascii_buffer(MAGIC_XSTAR, header, XSTAR_MAGIC_OFFSET) {
        return true;
    }
    // SCHILY.archtype in the global PAX header names the format
    if let Some(archtype) = archtype {
        return archtype == "xustar" || archtype == "exustar";
    }
    // Check if this is XUSTAR
    !(is_invalid_prefix(header)
        || is_invalid_xtar_time(header, XSTAR_ATIME_OFFSET, ATIMELEN_XSTAR)
        || is_invalid_xtar_time(header, XSTAR_CTIME_OFFSET, CTIMELEN_XSTAR))
}

fn is_invalid_prefix(header: &[u8; 512]) -> bool {
    // prefix[130] is guaranteed to be '\0' with XSTAR/XUSTAR
    if header[XSTAR_PREFIX_OFFSET + 130] != 0 {
        // except when typeflag is 'M'
        if header[LF_OFFSET] != LF_MULTIVOLUME {
            return true;
        }
        // We come only here if we try to read in a GNU/xstar/xustar multivolume archive starting past volume #0
        if header[XSTAR_MULTIVOLUME_OFFSET] & 0x80 == 0
            && header[XSTAR_MULTIVOLUME_OFFSET + 11] != b' '
        {
            return true;
        }
    }
    false
}

fn is_invalid_xtar_time(buffer: &[u8], offset: usize, length: usize) -> bool {
    // If atime[0]...atime[10] or ctime[0]...ctime[10] is not a POSIX octal number it cannot be 'xstar'.
    if buffer[offset] & 0x80 == 0 {
        let last_index = length - 1;
        if buffer[offset..offset + last_index]
            .iter()
            .any(|b| !(b'0'..=b'7').contains(b))
        {
            return true;
        }
        // Check for both POSIX compliant end of number characters if not using base 256
        let b = buffer[offset + last_index];
        if b != b' ' && b != 0 {
            return true;
        }
    }
    false
}

/// `TarUtils.parseName(buffer, offset, length, encoding)`: up to the first
/// NUL, decoded (UTF-8, the default, replaces bad input with `?`; other
/// charsets fail on it).
fn parse_name_encoded(
    buffer: &[u8],
    offset: usize,
    length: usize,
    encoding: Option<&str>,
) -> Result<String, Corrupt> {
    let field = &buffer[offset..offset + length];
    let len = field.iter().position(|&b| b == 0).unwrap_or(length);
    if encoding.is_none() {
        return Ok(decode_utf8(&field[..len]));
    }
    super::decode_name(&field[..len], encoding).map_err(|_| Corrupt)
}

/// `TarUtils.parseOctalOrBinary`.
fn parse_octal_or_binary(buffer: &[u8], offset: usize, length: usize) -> Result<i64, Corrupt> {
    if buffer[offset] & 0x80 == 0 {
        return parse_octal(buffer, offset, length);
    }
    let negative = buffer[offset] == 0xff;
    if length < 9 {
        return Ok(parse_binary_long(buffer, offset, length, negative));
    }
    parse_binary_big_integer(buffer, offset, length, negative)
}

/// `TarUtils.parseOctal`: leading spaces and trailing NULs and spaces are
/// skipped; any other non-octal digit is an error.
fn parse_octal(buffer: &[u8], offset: usize, length: usize) -> Result<i64, Corrupt> {
    let mut result: i64 = 0;
    let mut end = offset + length;
    let mut start = offset;
    if buffer[start] == 0 {
        return Ok(0);
    }
    // Skip leading spaces
    while start < end && buffer[start] == b' ' {
        start += 1;
    }
    // Trim all trailing NULs and spaces.
    let mut trailer = buffer[end - 1];
    while start < end && (trailer == 0 || trailer == b' ') {
        end -= 1;
        trailer = buffer[end - 1];
    }
    for &current in &buffer[start..end] {
        if !(b'0'..=b'7').contains(&current) {
            return Err(Corrupt);
        }
        result = (result << 3).wrapping_add(i64::from(current - b'0'));
    }
    Ok(result)
}

fn parse_binary_long(buffer: &[u8], offset: usize, length: usize, negative: bool) -> i64 {
    let mut val: i64 = 0;
    for i in 1..length {
        val = (val << 8).wrapping_add(i64::from(buffer[offset + i]));
    }
    if negative {
        // 2's complement
        val -= 1;
        val ^= (1i64 << ((length - 1) * 8)) - 1;
    }
    if negative { -val } else { val }
}

fn parse_binary_big_integer(
    buffer: &[u8],
    offset: usize,
    length: usize,
    negative: bool,
) -> Result<i64, Corrupt> {
    // new BigInteger(remainder): big-endian two's complement; at most
    // 11 bytes in a tar header, so i128 holds it
    let remainder = &buffer[offset + 1..offset + length];
    let mut val: i128 = if remainder.first().is_some_and(|b| b & 0x80 != 0) {
        -1
    } else {
        0
    };
    for &b in remainder {
        val = (val << 8) | i128::from(b);
    }
    if negative {
        // 2's complement: val.add(-1).not()
        val = !(val - 1);
    }
    let bit_length = if val < 0 {
        128 - (!val).leading_zeros()
    } else {
        128 - val.leading_zeros()
    };
    if bit_length > 63 {
        return Err(Corrupt);
    }
    let v = val as i64;
    Ok(if negative { v.wrapping_neg() } else { v })
}

/// `TarUtils.verifyCheckSum`: the stored sum (which may fail to parse)
/// against the unsigned and the signed byte sums.
fn verify_check_sum(header: &[u8; 512]) -> Result<bool, Corrupt> {
    let stored_sum = parse_octal(header, CHKSUM_OFFSET, CHKSUMLEN)?;
    let mut unsigned_sum: i64 = 0;
    let mut signed_sum: i64 = 0;
    for (i, &byte) in header.iter().enumerate() {
        let b = if (CHKSUM_OFFSET..CHKSUM_OFFSET + CHKSUMLEN).contains(&i) {
            b' '
        } else {
            byte
        };
        unsigned_sum += i64::from(b);
        signed_sum += i64::from(b as i8);
    }
    Ok(stored_sum == unsigned_sum || stored_sum == signed_sum)
}

/// `TarUtils.readSparseStructs`.
fn read_sparse_structs(
    buffer: &[u8],
    offset: usize,
    entries: usize,
) -> Result<Vec<(i64, i64)>, Corrupt> {
    let mut out = Vec::with_capacity(entries);
    for i in 0..entries {
        let at = offset + i * (SPARSE_OFFSET_LEN + SPARSE_NUMBYTES_LEN);
        let sparse_offset = parse_octal_or_binary(buffer, at, SPARSE_OFFSET_LEN)?;
        let numbytes = parse_octal_or_binary(buffer, at + SPARSE_OFFSET_LEN, SPARSE_NUMBYTES_LEN)?;
        if sparse_offset < 0 || numbytes < 0 {
            return Err(Corrupt);
        }
        out.push((sparse_offset, numbytes));
    }
    Ok(out)
}

/// `getNextEntry()` of a `TarArchiveInputStream` over `record` alone: the
/// first entry, `None` at the end of the archive (an all-zero record, or
/// an entry whose extension data would follow), or the error the stream
/// throws. The data an entry declares is past the end of this stream, so
/// reading it fails ("Truncated TAR archive") unless it is empty or a
/// directory's.
pub(crate) fn first_entry(record: &[u8; 512]) -> Result<Option<TarArchiveEntry>, Corrupt> {
    // getRecord: an EOF record ends the archive
    if record.iter().all(|&b| b == 0) {
        return Ok(None);
    }
    let entry = TarArchiveEntry::parse(record)?;
    let has_data = entry.size > 0 && !entry.is_directory();
    if entry.is_gnu_long_link_entry() || entry.is_gnu_long_name_entry() {
        // getLongNameData: the name data is truncated, or empty and
        // followed by no entry (Bugzilla 40334)
        return if has_data { Err(Corrupt) } else { Ok(None) };
    }
    if entry.is_global_pax_header() || entry.is_pax_header() {
        // the headers are truncated, or followed by no entry
        return Err(Corrupt);
    }
    if entry.is_old_gnu_sparse() {
        if entry.is_extended {
            // "premature end of tar archive. Didn't find extended_header ..."
            return Err(Corrupt);
        }
        entry.check_sparse_headers()?;
    }
    Ok(Some(entry))
}

// ---------------------------------------------------------------------------
// TarArchiveInputStream
// ---------------------------------------------------------------------------

const RECORD_SIZE: usize = 512;
const SMALL_BUFFER_SIZE: usize = 256;
const SPARSE_HEADERS_IN_EXTENSION_HEADER: usize = 21;
const SPARSELEN_GNU_SPARSE: usize = 504;

const GNU_SPARSE_OFFSET: &str = "GNU.sparse.offset";
const GNU_SPARSE_NUMBYTES: &str = "GNU.sparse.numbytes";
const GNU_SPARSE_MAP: &str = "GNU.sparse.map";
const GNU_SPARSE_NAME: &str = "GNU.sparse.name";
const GNU_SPARSE_SIZE: &str = "GNU.sparse.size";
const GNU_SPARSE_REALSIZE: &str = "GNU.sparse.realsize";

/// A `java.util.HashMap<String, String>`: iterated in Java's order (by
/// bucket of the spread `String.hashCode`, then insertion), as the PAX
/// headers are applied in that order and later keys win.
#[derive(Debug, Clone, Default)]
struct JavaHashMap {
    entries: Vec<(String, String)>,
    capacity: usize,
    threshold: usize,
}

fn java_string_hash(s: &str) -> i32 {
    s.encode_utf16()
        .fold(0i32, |h, u| h.wrapping_mul(31).wrapping_add(i32::from(u)))
}

impl JavaHashMap {
    /// `new HashMap<>(m)`.
    fn copy_of(m: &JavaHashMap) -> Self {
        let mut out = JavaHashMap::default();
        let s = m.entries.len();
        if s > 0 {
            let t = (s as f32 / 0.75 + 1.0) as usize;
            out.threshold = t.next_power_of_two();
        }
        for (k, v) in m.iter() {
            out.put(k, v);
        }
        out
    }

    fn resize(&mut self) {
        if self.capacity > 0 {
            self.capacity *= 2;
        } else if self.threshold > 0 {
            self.capacity = self.threshold;
        } else {
            self.capacity = 16;
        }
        self.threshold = (self.capacity as f32 * 0.75) as usize;
    }

    fn put(&mut self, key: &str, value: &str) {
        if let Some(e) = self.entries.iter_mut().find(|(k, _)| k == key) {
            e.1 = value.to_string();
            return;
        }
        if self.capacity == 0 {
            self.resize();
        }
        self.entries.push((key.to_string(), value.to_string()));
        if self.entries.len() > self.threshold {
            self.resize();
        }
    }

    fn remove(&mut self, key: &str) {
        self.entries.retain(|(k, _)| k != key);
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The entries in Java's iteration order.
    fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        let cap = self.capacity.max(1);
        let mut order: Vec<usize> = (0..self.entries.len()).collect();
        order.sort_by_key(|&i| {
            let h = java_string_hash(&self.entries[i].0);
            let spread = h ^ ((h as u32) >> 16) as i32;
            (spread as u32 as usize) & (cap - 1)
        });
        order
            .into_iter()
            .map(|i| (self.entries[i].0.as_str(), self.entries[i].1.as_str()))
    }
}

fn corrupted(message: impl Into<String>) -> io::Error {
    io::Error::other(message.into())
}

/// `ParsingUtils.parseLongValue(s)`.
fn parse_long_value(s: &str) -> io::Result<i64> {
    super::ar::parse_long(s, 10)
        .ok_or_else(|| corrupted(format!("Unable to parse long from string value: {s}")))
}

/// `ParsingUtils.parseIntValue(s)`.
fn parse_int_value(s: &str) -> io::Result<i64> {
    super::ar::parse_long(s, 10)
        .filter(|v| i32::try_from(*v).is_ok())
        .ok_or_else(|| corrupted(format!("Unable to parse int from string value: {s}")))
}

/// `TarArchiveEntry.parseInstantFromDecimalSeconds`, as epoch millis
/// (`Date` precision).
fn parse_decimal_seconds_millis(value: &str) -> io::Result<i64> {
    let invalid = || {
        corrupted(format!(
            "Corrupted PAX header. Time field value is invalid '{value}'"
        ))
    };
    let (negative, body) = match value.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, value),
    };
    let (int, frac) = match body.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (body, None),
    };
    let digits = |s: &str| (1..=19).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(int) || frac.is_some_and(|f| !digits(f)) {
        return Err(invalid());
    }
    let seconds: i128 = int.parse().map_err(|_| invalid())?;
    let nanos: i128 = frac.map_or(0, |f| {
        let mut f = f.to_string();
        f.truncate(9);
        while f.len() < 9 {
            f.push('0');
        }
        f.parse().unwrap_or(0)
    });
    let mut total = seconds * 1_000_000_000 + nanos;
    if negative {
        total = -total;
    }
    let millis = total.div_euclid(1_000_000);
    i64::try_from(millis).map_err(|_| invalid())
}

impl TarArchiveEntry {
    /// `updateEntryFromPaxHeaders(headers)`.
    fn update_from_pax_headers(&mut self, headers: &JavaHashMap) -> io::Result<()> {
        for (key, val) in headers.iter() {
            self.process_pax_header(key, val, headers)?;
        }
        Ok(())
    }

    /// `processPaxHeader(key, val, headers)`: the keys that change what
    /// this port keeps, and the checks the others make.
    fn process_pax_header(
        &mut self,
        key: &str,
        val: &str,
        headers: &JavaHashMap,
    ) -> io::Result<()> {
        match key {
            "path" => self.name = val.to_string(),
            "linkpath" => self.link_name = val.to_string(),
            "gid" | "uid" => {
                parse_long_value(val)?;
            }
            "gname" => self.group_name = val.to_string(),
            "uname" => self.user_name = val.to_string(),
            "size" => {
                let size = parse_long_value(val)?;
                if size < 0 {
                    return Err(corrupted("Corrupted TAR archive. Entry size is negative"));
                }
                self.size = size;
            }
            "mtime" => self.m_time_millis = parse_decimal_seconds_millis(val)?,
            "atime" | "ctime" | "LIBARCHIVE.creationtime" => {
                parse_decimal_seconds_millis(val)?;
            }
            "SCHILY.devminor" => {
                if parse_int_value(val)? < 0 {
                    return Err(corrupted("Corrupted TAR archive. Dev-Minor is negative"));
                }
            }
            "SCHILY.devmajor" => {
                if parse_int_value(val)? < 0 {
                    return Err(corrupted("Corrupted TAR archive. Dev-Major is negative"));
                }
            }
            GNU_SPARSE_SIZE => {
                // fillGNUSparse0xData
                self.pax_gnu_sparse = true;
                self.real_size = parse_int_value(headers.get(GNU_SPARSE_SIZE).unwrap_or(""))?;
                if let Some(name) = headers.get(GNU_SPARSE_NAME) {
                    self.name = name.to_string();
                }
            }
            GNU_SPARSE_REALSIZE => {
                // fillGNUSparse1xData
                self.pax_gnu_sparse = true;
                self.pax_gnu_1x_sparse = true;
                if let Some(name) = headers.get(GNU_SPARSE_NAME) {
                    self.name = name.to_string();
                }
                if let Some(real) = headers.get(GNU_SPARSE_REALSIZE) {
                    self.real_size = parse_int_value(real)?;
                }
            }
            "SCHILY.filetype" if val == "sparse" => {
                // fillStarSparseData
                self.star_sparse = true;
                if let Some(real) = headers.get("SCHILY.realsize") {
                    self.real_size = parse_long_value(real)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// One of `buildSparseInputStreams`' bounded streams: zeros for a hole,
/// or entry data.
#[derive(Debug, Clone, Copy)]
enum SparseSegment {
    Zero(i64),
    Data(i64),
}

/// `TarArchiveInputStream(in, encoding)` (block 10240, record 512, not
/// lenient). `None` is the platform default, UTF-8.
pub struct TarArchiveInputStream<R> {
    input: R,
    encoding: Option<String>,
    at_eof: bool,
    entry_size: i64,
    entry_offset: i64,
    sparse: Option<Vec<SparseSegment>>,
    current_sparse_index: usize,
    curr: Option<TarArchiveEntry>,
    global_pax_headers: JavaHashMap,
    global_sparse_headers: Vec<(i64, i64)>,
}

impl<R> std::fmt::Debug for TarArchiveInputStream<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TarArchiveInputStream")
            .field("curr", &self.curr)
            .finish_non_exhaustive()
    }
}

impl<R: Read> TarArchiveInputStream<R> {
    pub fn new(input: R, encoding: Option<&str>) -> Self {
        TarArchiveInputStream {
            input,
            encoding: encoding.map(str::to_string),
            at_eof: false,
            entry_size: 0,
            entry_offset: 0,
            sparse: None,
            current_sparse_index: 0,
            curr: None,
            global_pax_headers: JavaHashMap::default(),
            global_sparse_headers: Vec::new(),
        }
    }

    /// `getCurrentEntry()`.
    pub fn get_current_entry(&self) -> Option<&TarArchiveEntry> {
        self.curr.as_ref()
    }

    fn is_directory(&self) -> bool {
        self.curr
            .as_ref()
            .is_some_and(TarArchiveEntry::is_directory)
    }

    fn available(&self) -> i64 {
        if self.is_directory() {
            return 0;
        }
        let real = self.curr.as_ref().map_or(0, TarArchiveEntry::get_real_size);
        (real - self.entry_offset).min(i64::from(i32::MAX))
    }

    /// `readRecord()`: `None` on a short read.
    fn read_record(&mut self) -> io::Result<Option<[u8; RECORD_SIZE]>> {
        let mut record = [0u8; RECORD_SIZE];
        let n = read_fully(&mut self.input, &mut record)?;
        Ok((n == RECORD_SIZE).then_some(record))
    }

    /// `getRecord()`: `None` at the end of the archive. Java then reads a
    /// second EOF record and the rest of the block; neither changes what
    /// is read, so this stops.
    fn get_record(&mut self) -> io::Result<Option<[u8; RECORD_SIZE]>> {
        let header = self.read_record()?;
        self.at_eof = header.as_ref().is_none_or(|r| r.iter().all(|&b| b == 0));
        if self.at_eof {
            return Ok(None);
        }
        Ok(header)
    }

    /// `getNextTarEntry()`.
    pub fn get_next_tar_entry(&mut self) -> io::Result<Option<TarArchiveEntry>> {
        if self.at_eof {
            return Ok(None);
        }
        if self.curr.is_some() {
            // Skip will only go to the end of the current entry
            io::copy(&mut ReadThrough(self), &mut io::sink())?;
            // skip to the end of the last record
            self.skip_record_padding()?;
        }
        let Some(header) = self.get_record()? else {
            // hit EOF
            self.curr = None;
            return Ok(None);
        };
        let archtype = self
            .global_pax_headers
            .get("SCHILY.archtype")
            .map(str::to_string);
        let entry =
            TarArchiveEntry::parse_with(&header, self.encoding.as_deref(), archtype.as_deref())
                .map_err(|_| corrupted("Corrupted TAR archive."))?;
        self.entry_offset = 0;
        self.entry_size = entry.size;
        self.curr = Some(entry);
        if self.curr().is_gnu_long_link_entry() {
            let Some(long_link_data) = self.get_long_name_data()? else {
                return Ok(None);
            };
            let link = super::decode_name(&long_link_data, self.encoding.as_deref())?;
            self.curr_mut().link_name = link;
        }
        if self.curr().is_gnu_long_name_entry() {
            let Some(long_name_data) = self.get_long_name_data()? else {
                return Ok(None);
            };
            let name = super::decode_name(&long_name_data, self.encoding.as_deref())?;
            let directory = {
                let e = self.curr_mut();
                e.name = name.clone();
                e.is_directory()
            };
            if directory && !name.ends_with('/') {
                self.curr_mut().name = format!("{name}/");
            }
        }
        if self.curr().is_global_pax_header() {
            // Process Global Pax headers
            self.read_global_pax_headers()?;
        }
        if self.curr().is_pax_header() {
            // Process Pax headers
            self.pax_headers()?;
        } else if !self.global_pax_headers.is_empty() {
            let headers = self.global_pax_headers.clone();
            let sparse = self.global_sparse_headers.clone();
            self.apply_pax_headers_to_current_entry(&headers, sparse)?;
        }
        if self.curr().is_old_gnu_sparse() {
            // Process sparse files
            self.read_old_gnu_sparse()?;
        }
        self.entry_size = self.curr().size;
        Ok(self.curr.clone())
    }

    fn curr(&self) -> &TarArchiveEntry {
        self.curr.as_ref().expect("a current entry")
    }

    fn curr_mut(&mut self) -> &mut TarArchiveEntry {
        self.curr.as_mut().expect("a current entry")
    }

    fn apply_pax_headers_to_current_entry(
        &mut self,
        headers: &JavaHashMap,
        sparse_headers: Vec<(i64, i64)>,
    ) -> io::Result<()> {
        let e = self.curr_mut();
        e.update_from_pax_headers(headers)?;
        e.sparse_headers = sparse_headers;
        Ok(())
    }

    /// `getLongNameData()`: the entry's data without trailing NULs, read
    /// before the entry it names; `None` if no entry follows.
    fn get_long_name_data(&mut self) -> io::Result<Option<Vec<u8>>> {
        let mut long_name = Vec::new();
        let mut small = [0u8; SMALL_BUFFER_SIZE];
        loop {
            let n = self.read_entry(&mut small)?;
            if n == 0 {
                break;
            }
            long_name.extend_from_slice(&small[..n]);
        }
        self.get_next_tar_entry()?;
        if self.curr.is_none() {
            return Ok(None);
        }
        while long_name.last() == Some(&0) {
            long_name.pop();
        }
        Ok(Some(long_name))
    }

    fn read_global_pax_headers(&mut self) -> io::Result<()> {
        let globals = self.global_pax_headers.clone();
        let mut sparse = std::mem::take(&mut self.global_sparse_headers);
        let size = self.entry_size;
        let headers = parse_pax_headers(self, &mut sparse, &globals, size);
        self.global_sparse_headers = sparse;
        self.global_pax_headers = headers?;
        // Get the actual file entry
        self.get_next_tar_entry()?;
        if self.curr.is_none() {
            return Err(corrupted("Error detected parsing the pax header"));
        }
        Ok(())
    }

    fn pax_headers(&mut self) -> io::Result<()> {
        let mut sparse_headers = Vec::new();
        let globals = self.global_pax_headers.clone();
        let size = self.entry_size;
        let headers = parse_pax_headers(self, &mut sparse_headers, &globals, size)?;
        if let Some(map) = headers.get(GNU_SPARSE_MAP) {
            sparse_headers = parse_from_pax01_sparse_headers(map)?;
        }
        // Get the actual file entry
        self.get_next_tar_entry()?;
        if self.curr.is_none() {
            return Err(corrupted(
                "premature end of tar archive. Didn't find any entry after PAX header.",
            ));
        }
        self.apply_pax_headers_to_current_entry(&headers, sparse_headers)?;
        if self.curr().pax_gnu_1x_sparse {
            let sparse = parse_pax1x_sparse_headers(&mut self.input, RECORD_SIZE as i64)?;
            self.curr_mut().sparse_headers = sparse;
        }
        self.build_sparse_input_streams()
    }

    fn read_old_gnu_sparse(&mut self) -> io::Result<()> {
        if self.curr().is_extended {
            loop {
                let Some(header) = self.get_record()? else {
                    return Err(corrupted(
                        "premature end of tar archive. Didn't find extended_header after \
                         header with extended flag.",
                    ));
                };
                // TarArchiveSparseEntry
                let structs =
                    read_sparse_structs(&header, 0, SPARSE_HEADERS_IN_EXTENSION_HEADER)
                        .map_err(|_| corrupted("Corrupted TAR archive, sparse entry is invalid"))?;
                let extended = header[SPARSELEN_GNU_SPARSE] == 1;
                self.curr_mut().sparse_headers.extend(structs);
                if !extended {
                    break;
                }
            }
        }
        self.build_sparse_input_streams()
    }

    fn build_sparse_input_streams(&mut self) -> io::Result<()> {
        let ordered = self.curr().ordered_sparse_headers().map_err(|_| {
            corrupted("Corrupted TAR archive. Sparse blocks overlap or extend past the entry")
        })?;
        let mut segments = Vec::new();
        let mut offset = 0i64;
        for (sparse_offset, numbytes) in ordered {
            let zero_block_size = sparse_offset - offset;
            if zero_block_size < 0 {
                return Err(corrupted("Corrupted struct sparse detected"));
            }
            if zero_block_size > 0 {
                segments.push(SparseSegment::Zero(zero_block_size));
            }
            if numbytes > 0 {
                segments.push(SparseSegment::Data(numbytes));
            }
            offset = sparse_offset + numbytes;
        }
        self.current_sparse_index = 0;
        self.sparse = Some(segments);
        Ok(())
    }

    fn skip_record_padding(&mut self) -> io::Result<()> {
        let record = RECORD_SIZE as i64;
        if !self.is_directory() && self.entry_size > 0 && self.entry_size % record != 0 {
            let num_records = self.entry_size / record + 1;
            let padding = num_records * record - self.entry_size;
            let skipped = io::copy(&mut (&mut self.input).take(padding as u64), &mut io::sink())?;
            if skipped != padding as u64 {
                return Err(corrupted("Truncated TAR archive"));
            }
        }
        Ok(())
    }

    /// `readSparse(buf, offset, numToRead)`: 0 is Java's -1.
    fn read_sparse(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let count = match self.sparse.as_ref() {
            Some(s) if !s.is_empty() => s.len(),
            _ => return self.input.read(buf),
        };
        if self.current_sparse_index >= count {
            return Ok(0);
        }
        let read_len = self.read_segment(buf)?;
        if self.current_sparse_index == count - 1 {
            return Ok(read_len);
        }
        if read_len == 0 {
            self.current_sparse_index += 1;
            return self.read_sparse(buf);
        }
        if read_len < buf.len() {
            self.current_sparse_index += 1;
            let next = self.read_sparse(&mut buf[read_len..])?;
            return Ok(read_len + next);
        }
        Ok(read_len)
    }

    /// One bounded segment's read.
    fn read_segment(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let i = self.current_sparse_index;
        let segment = self.sparse.as_ref().expect("segments")[i];
        match segment {
            SparseSegment::Zero(left) => {
                let n = (buf.len() as i64).min(left) as usize;
                buf[..n].fill(0);
                self.sparse.as_mut().expect("segments")[i] = SparseSegment::Zero(left - n as i64);
                Ok(n)
            }
            SparseSegment::Data(left) => {
                let want = (buf.len() as i64).min(left) as usize;
                if want == 0 {
                    return Ok(0);
                }
                let n = self.input.read(&mut buf[..want])?;
                self.sparse.as_mut().expect("segments")[i] = SparseSegment::Data(left - n as i64);
                Ok(n)
            }
        }
    }

    /// `read(buf, offset, numToRead)`: 0 is the end of the entry.
    fn read_entry(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if self.at_eof || self.is_directory() {
            return Ok(0);
        }
        let Some(curr) = &self.curr else {
            return Err(io::Error::other("No current tar entry"));
        };
        if self.entry_offset >= curr.get_real_size() {
            return Ok(0);
        }
        let sparse = curr.is_sparse();
        let num_to_read = (buf.len() as i64).min(self.available()) as usize;
        let total_read = if sparse {
            self.read_sparse(&mut buf[..num_to_read])?
        } else {
            self.input.read(&mut buf[..num_to_read])?
        };
        if total_read == 0 {
            return Err(corrupted("Truncated TAR archive"));
        }
        self.entry_offset += total_read as i64;
        Ok(total_read)
    }
}

/// `IOUtils.skip(this, Long.MAX_VALUE)` and `parsePaxHeaders(this, ...)`
/// read the entry through the stream.
struct ReadThrough<'a, R>(&'a mut TarArchiveInputStream<R>);

impl<R: Read> Read for ReadThrough<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read_entry(buf)
    }
}

impl<R: Read> Read for TarArchiveInputStream<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.read_entry(buf)
    }
}

impl<R: Read + Send> super::ArchiveInputStream for TarArchiveInputStream<R> {
    fn get_next_entry(&mut self) -> io::Result<Option<super::ArchiveEntry>> {
        Ok(self.get_next_tar_entry()?.map(|e| {
            let directory = e.is_directory();
            super::ArchiveEntry::new(e.name, e.size, Some(e.m_time_millis), directory)
        }))
    }

    fn name(&self) -> &'static str {
        super::names::TAR
    }
}

fn read_one(input: &mut dyn Read) -> io::Result<i32> {
    let mut b = [0u8; 1];
    Ok(match read_fully(input, &mut b)? {
        0 => -1,
        _ => i32::from(b[0]),
    })
}

/// `TarUtils.parsePaxHeaders(inputStream, sparseHeaders, globalPaxHeaders,
/// headerSize)`.
fn parse_pax_headers<R: Read>(
    stream: &mut TarArchiveInputStream<R>,
    sparse_headers: &mut Vec<(i64, i64)>,
    global_pax_headers: &JavaHashMap,
    header_size: i64,
) -> io::Result<JavaHashMap> {
    let mut input = ReadThrough(stream);
    let mut headers = JavaHashMap::copy_of(global_pax_headers);
    let mut offset: Option<i64> = None;
    let mut total_read: i64 = 0;
    loop {
        // get length
        let mut ch;
        let mut len: i64 = 0;
        let mut read: i64 = 0;
        loop {
            ch = read_one(&mut input)?;
            if ch == -1 {
                break;
            }
            read += 1;
            total_read += 1;
            if ch == i32::from(b'\n') {
                // blank line in header
                break;
            }
            if ch == i32::from(b' ') {
                // End of length string
                let mut coll = Vec::new();
                loop {
                    ch = read_one(&mut input)?;
                    if ch == -1 {
                        break;
                    }
                    read += 1;
                    total_read += 1;
                    if total_read < 0 || header_size >= 0 && total_read >= header_size {
                        break;
                    }
                    if ch == i32::from(b'=') {
                        // end of keyword
                        let keyword = decode_utf8(&coll);
                        let rest_len = len - read;
                        if rest_len <= 1 {
                            // only NL
                            headers.remove(&keyword);
                        } else if header_size >= 0 && rest_len > header_size - total_read {
                            return Err(corrupted(format!(
                                "Paxheader value size {rest_len} exceeds size of header record"
                            )));
                        } else {
                            let rest = read_range(&mut input, rest_len as usize)?;
                            if rest.len() as i64 != rest_len {
                                return Err(corrupted(format!(
                                    "Failed to read Paxheader. Expected {rest_len} bytes, read {}",
                                    rest.len()
                                )));
                            }
                            total_read += rest_len;
                            if rest[rest.len() - 1] != b'\n' {
                                return Err(corrupted(
                                    "Failed to read Paxheader.Value should end with a newline",
                                ));
                            }
                            let value = decode_utf8(&rest[..rest.len() - 1]);
                            headers.put(&keyword, &value);
                            if keyword == GNU_SPARSE_OFFSET {
                                if let Some(o) = offset {
                                    sparse_headers.push((o, 0));
                                }
                                let o: i64 = value.parse().map_err(|_| {
                                    corrupted(format!(
                                        "Failed to read Paxheader.{GNU_SPARSE_OFFSET} contains a \
                                         non-numeric value"
                                    ))
                                })?;
                                if o < 0 {
                                    return Err(corrupted(format!(
                                        "Failed to read Paxheader.{GNU_SPARSE_OFFSET} contains \
                                         negative value"
                                    )));
                                }
                                offset = Some(o);
                            }
                            if keyword == GNU_SPARSE_NUMBYTES {
                                let Some(o) = offset else {
                                    return Err(corrupted(format!(
                                        "Failed to read Paxheader.{GNU_SPARSE_OFFSET} is expected \
                                         before GNU.sparse.numbytes shows up."
                                    )));
                                };
                                let numbytes = parse_long_value(&value)?;
                                if numbytes < 0 {
                                    return Err(corrupted(format!(
                                        "Failed to read Paxheader.{GNU_SPARSE_NUMBYTES} contains \
                                         negative value"
                                    )));
                                }
                                sparse_headers.push((o, numbytes));
                                offset = None;
                            }
                        }
                        break;
                    }
                    coll.push(ch as u8);
                }
                // Processed single header
                break;
            }
            if !(i32::from(b'0')..=i32::from(b'9')).contains(&ch) {
                return Err(corrupted(
                    "Failed to read Paxheader. Encountered a non-number while reading length",
                ));
            }
            len = len
                .wrapping_mul(10)
                .wrapping_add(i64::from(ch - i32::from(b'0')));
        }
        if ch == -1 {
            // EOF
            break;
        }
    }
    if let Some(o) = offset {
        sparse_headers.push((o, 0));
    }
    Ok(headers)
}

/// `TarUtils.parseFromPAX01SparseHeaders(sparseMap)`.
fn parse_from_pax01_sparse_headers(sparse_map: &str) -> io::Result<Vec<(i64, i64)>> {
    // String.split(","): trailing empty strings are dropped
    let mut parts: Vec<&str> = sparse_map.split(',').collect();
    while parts.last() == Some(&"") {
        parts.pop();
    }
    if parts.len() % 2 == 1 {
        return Err(corrupted(
            "Corrupted TAR archive. Bad format in GNU.sparse.map PAX Header",
        ));
    }
    let mut out = Vec::new();
    for pair in parts.chunks(2) {
        let sparse_offset = parse_long_value(pair[0])?;
        if sparse_offset < 0 {
            return Err(corrupted(
                "Corrupted TAR archive. Sparse struct offset contains negative value",
            ));
        }
        let sparse_numbytes = parse_long_value(pair[1])?;
        if sparse_numbytes < 0 {
            return Err(corrupted(
                "Corrupted TAR archive. Sparse struct numbytes contains negative value",
            ));
        }
        out.push((sparse_offset, sparse_numbytes));
    }
    Ok(out)
}

/// `TarUtils.readLineOfNumberForPax1x`: `(value, bytes read)`.
fn read_line_of_number_for_pax1x(input: &mut dyn Read) -> io::Result<(i64, i64)> {
    let mut result: i64 = 0;
    let mut bytes_read: i64 = 0;
    loop {
        let number = read_one(input)?;
        if number == i32::from(b'\n') {
            break;
        }
        bytes_read += 1;
        if number == -1 {
            return Err(corrupted(
                "Unexpected EOF when reading parse information of 1.X PAX format",
            ));
        }
        if !(i32::from(b'0')..=i32::from(b'9')).contains(&number) {
            return Err(corrupted(
                "Corrupted TAR archive. Non-numeric value in sparse headers block",
            ));
        }
        result = result
            .wrapping_mul(10)
            .wrapping_add(i64::from(number - i32::from(b'0')));
    }
    bytes_read += 1;
    Ok((result, bytes_read))
}

/// `TarUtils.parsePAX1XSparseHeaders(inputStream, recordSize)`: read from
/// the raw input, past the stream's entry accounting.
fn parse_pax1x_sparse_headers(
    input: &mut dyn Read,
    record_size: i64,
) -> io::Result<Vec<(i64, i64)>> {
    let mut sparse_headers = Vec::new();
    let mut bytes_read: i64 = 0;
    let (mut count, n) = read_line_of_number_for_pax1x(input)?;
    if count < 0 {
        return Err(corrupted(
            "Corrupted TAR archive. Negative value in sparse headers block",
        ));
    }
    bytes_read += n;
    while count > 0 {
        count -= 1;
        let (sparse_offset, n) = read_line_of_number_for_pax1x(input)?;
        if sparse_offset < 0 {
            return Err(corrupted(
                "Corrupted TAR archive. Sparse header block offset contains negative value",
            ));
        }
        bytes_read += n;
        let (sparse_numbytes, n) = read_line_of_number_for_pax1x(input)?;
        if sparse_numbytes < 0 {
            return Err(corrupted(
                "Corrupted TAR archive. Sparse header block numbytes contains negative value",
            ));
        }
        bytes_read += n;
        sparse_headers.push((sparse_offset, sparse_numbytes));
    }
    let bytes_to_skip = record_size - bytes_read % record_size;
    io::copy(&mut input.take(bytes_to_skip as u64), &mut io::sink())?;
    Ok(sparse_headers)
}
