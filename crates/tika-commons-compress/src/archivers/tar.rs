// SPDX-License-Identifier: Apache-2.0

//! `org.apache.commons.compress.archivers.tar`: the signature check and
//! the header parse `ArchiveStreamFactory.detect` runs over a tar stream
//! of one 512-byte record (`TarArchiveInputStream.matches`,
//! `getNextEntry`, `TarArchiveEntry`'s header parse and `TarUtils`).

use crate::utils::{decode_utf8, match_ascii_buffer};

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

/// The header fields of a `TarArchiveEntry` that `detect` looks at.
#[derive(Debug, Clone)]
pub struct TarArchiveEntry {
    name: String,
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

    fn is_old_gnu_sparse(&self) -> bool {
        self.link_flag == LF_GNUTYPE_SPARSE
    }

    /// `TarArchiveEntry(globalPaxHeaders = {}, header, UTF-8, lenient =
    /// false)`: `parseUstarHeaderBlock`.
    fn parse(header: &[u8; 512]) -> Result<Self, Corrupt> {
        let mut offset = 0;
        // parseTarHeaderBlock
        let mut name = parse_name(header, offset, NAMELEN);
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
        let _m_time = parse_octal_or_binary(header, offset, MODTIMELEN)?;
        offset += MODTIMELEN;
        let check_sum_ok = verify_check_sum(header)?;
        offset += CHKSUMLEN;
        let link_flag = header[offset];
        offset += 1;
        let _link_name = parse_name(header, offset, NAMELEN);
        // parseUstarHeaderBlock
        offset += NAMELEN;
        // magic and version: TarUtils.parseName without an encoding
        offset += MAGICLEN + VERSIONLEN;
        let user_name = parse_name(header, offset, UNAMELEN);
        offset += UNAMELEN;
        let group_name = parse_name(header, offset, GNAMELEN);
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
            user_name,
            group_name,
            link_flag,
            check_sum_ok,
            size,
            is_extended: false,
            real_size: 0,
            sparse_headers: Vec::new(),
        };
        match evaluate_type(header) {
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
                let xstar_prefix = parse_name(header, offset, PREFIXLEN_XSTAR);
                offset += PREFIXLEN_XSTAR;
                if !xstar_prefix.is_empty() {
                    name = format!("{xstar_prefix}/{name}");
                }
                let _a_time = parse_octal_or_binary(header, offset, ATIMELEN_XSTAR)?;
                offset += ATIMELEN_XSTAR;
                let _c_time = parse_octal_or_binary(header, offset, CTIMELEN_XSTAR)?;
            }
            Format::Posix => {
                let prefix = parse_name(header, offset, PREFIXLEN);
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

    /// `getOrderedSparseHeaders()` with its checks, as
    /// `buildSparseInputStreams` calls it.
    fn check_sparse_headers(&self) -> Result<(), Corrupt> {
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
            && offset + numbytes > self.real_size
        {
            // "Sparse block extends beyond real size of the entry"
            return Err(Corrupt);
        }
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
fn evaluate_type(header: &[u8; 512]) -> Format {
    if match_ascii_buffer(MAGIC_GNU, header, MAGIC_OFFSET) {
        return Format::OldGnu;
    }
    if match_ascii_buffer(MAGIC_POSIX, header, MAGIC_OFFSET) && is_xstar(header) {
        return Format::Xstar;
    }
    Format::Posix
}

/// `isXstar(globalPaxHeaders = {}, header)`.
fn is_xstar(header: &[u8; 512]) -> bool {
    // Check if this is XSTAR
    if match_ascii_buffer(MAGIC_XSTAR, header, XSTAR_MAGIC_OFFSET) {
        return true;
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

/// `TarUtils.parseName(buffer, offset, length, UTF-8)`: up to the first
/// NUL, decoded (never fails: UTF-8 replaces bad input with `?`).
fn parse_name(buffer: &[u8], offset: usize, length: usize) -> String {
    let field = &buffer[offset..offset + length];
    let len = field.iter().position(|&b| b == 0).unwrap_or(length);
    decode_utf8(&field[..len])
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
