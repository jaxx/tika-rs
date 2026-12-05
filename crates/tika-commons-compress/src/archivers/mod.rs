// SPDX-License-Identifier: Apache-2.0

//! `org.apache.commons.compress.archivers`: `ArchiveStreamFactory.detect`
//! and the archive formats Tika reads through this crate.

use std::io;

pub mod tar;
pub mod zip;

/// `ArchiveStreamFactory` names.
pub mod names {
    pub const AR: &str = "ar";
    pub const ARJ: &str = "arj";
    pub const CPIO: &str = "cpio";
    pub const DUMP: &str = "dump";
    pub const JAR: &str = "jar";
    pub const TAR: &str = "tar";
    pub const ZIP: &str = "zip";
    pub const SEVEN_Z: &str = "7z";
}

const SIGNATURE_SIZE: usize = 12;
const DUMP_SIGNATURE_SIZE: usize = 32;
const TAR_HEADER_SIZE: usize = 512;
const TAR_TEST_ENTRY_COUNT: usize = 10;

/// `ArchiveStreamFactory.detect(new ByteArrayInputStream(data))`: the
/// archive format `data` starts with, or an error ("No Archiver found for
/// the stream signature"). Only the first 512 bytes are looked at.
pub fn detect(data: &[u8]) -> io::Result<&'static str> {
    // each read is a fresh mark/readFully/reset over the stream: a
    // zero-filled array and the count of the bytes that were there
    let signature = prefix::<SIGNATURE_SIZE>(data);
    let signature_length = data.len().min(SIGNATURE_SIZE);
    // For now JAR files are detected as ZIP files.
    if zip::matches(&signature, signature_length) {
        return Ok(names::ZIP);
    }
    // (JarArchiveInputStream.matches is ZipArchiveInputStream.matches)
    if ar_matches(&signature, signature_length) {
        return Ok(names::AR);
    }
    if cpio_matches(&signature, signature_length) {
        return Ok(names::CPIO);
    }
    if arj_matches(&signature, signature_length) {
        return Ok(names::ARJ);
    }
    if seven_z_matches(&signature, signature_length) {
        return Ok(names::SEVEN_Z);
    }
    // Dump needs a bigger buffer to check the signature;
    let dumpsig = prefix::<DUMP_SIGNATURE_SIZE>(data);
    if dump_matches(&dumpsig, data.len().min(DUMP_SIGNATURE_SIZE)) {
        return Ok(names::DUMP);
    }
    // Tar needs an even bigger buffer to check the signature; read the first block
    let tar_header = prefix::<TAR_HEADER_SIZE>(data);
    let signature_length = data.len().min(TAR_HEADER_SIZE);
    if tar::matches(&tar_header, signature_length) {
        return Ok(names::TAR);
    }
    // COMPRESS-117
    if signature_length >= TAR_HEADER_SIZE && compress_117(&tar_header) {
        return Ok(names::TAR);
    }
    Err(io::Error::other(
        "No Archiver found for the stream signature",
    ))
}

/// The first `N` bytes of `data`, zero-filled past its end.
fn prefix<const N: usize>(data: &[u8]) -> [u8; N] {
    let mut out = [0u8; N];
    let n = data.len().min(N);
    out[..n].copy_from_slice(&data[..n]);
    out
}

/// `ArArchiveInputStream.matches`: `!<arch>\n`.
fn ar_matches(signature: &[u8], length: usize) -> bool {
    length >= 8 && signature[..8] == *b"!<arch>\n"
}

/// `CpioArchiveInputStream.matches`: the binary magic either way round,
/// or `07070` followed by `1`, `2` or `7`.
fn cpio_matches(signature: &[u8], length: usize) -> bool {
    if length < 6 {
        return false;
    }
    // Check binary values
    if signature[0] == 0x71 && signature[1] == 0xc7 || signature[1] == 0x71 && signature[0] == 0xc7
    {
        return true;
    }
    // Check Ascii (String) values
    // 3037 3037 30nn
    signature[..5] == *b"07070" && matches!(signature[5], b'1' | b'2' | b'7')
}

/// `ArjArchiveInputStream.matches`.
fn arj_matches(signature: &[u8], length: usize) -> bool {
    length >= 2 && signature[0] == 0x60 && signature[1] == 0xEA
}

/// `SevenZFile.matches`.
fn seven_z_matches(signature: &[u8], length: usize) -> bool {
    const SIGNATURE: [u8; 6] = [b'7', b'z', 0xBC, 0xAF, 0x27, 0x1C];
    length >= SIGNATURE.len() && signature[..SIGNATURE.len()] == SIGNATURE
}

/// `DumpArchiveInputStream.matches` over the 32-byte buffer (never the
/// 1024 bytes its checksum test needs): the NFS magic at offset 24.
fn dump_matches(buffer: &[u8], length: usize) -> bool {
    const NFS_MAGIC: i32 = 60012;
    // do we have enough of the header?
    if length < 32 {
        return false;
    }
    // this will work in a pinch.
    i32::from_le_bytes([buffer[24], buffer[25], buffer[26], buffer[27]]) == NFS_MAGIC
}

/// `ArchiveStreamFactory.isName`: empty, or ASCII without control
/// characters.
fn is_name(value: &str) -> bool {
    value.chars().all(|ch| ch > '\u{1f}' && ch < '\u{80}')
}

/// The COMPRESS-117 check: the first block read as a tar stream must
/// give a non-directory entry with a good checksum and ASCII names, or
/// (COMPRESS-191) directories with good checksums. Any error means "not
/// tar".
fn compress_117(tar_header: &[u8; TAR_HEADER_SIZE]) -> bool {
    // new TarArchiveInputStream(new ByteArrayInputStream(tarHeader))
    let Ok(mut entry) = tar::first_entry(tar_header) else {
        return false;
    };
    // try to find the first non-directory entry within the first 10 entries.
    let mut count = 0;
    if entry
        .as_ref()
        .is_some_and(|e| e.is_directory() && e.is_check_sum_ok())
        && count < TAR_TEST_ENTRY_COUNT
    {
        count += 1;
        // the stream holds this one block: the next entry is its end
        entry = None;
    }
    entry.is_some_and(|e| {
        e.is_check_sum_ok()
            && !e.is_directory()
            && is_name(e.group_name())
            && is_name(e.name())
            && is_name(e.user_name())
    }) || count > 0
}
