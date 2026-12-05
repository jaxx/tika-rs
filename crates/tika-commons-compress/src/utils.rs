// SPDX-License-Identifier: Apache-2.0

//! `ArchiveUtils`, commons-io `IOUtils` reads, and the UTF-8 name decoding
//! of `ZipEncodingHelper`.

use std::io::{self, Read};

use tika_core::java::nio::charset::Charset;

/// `ArchiveUtils.matchAsciiBuffer(expected, buffer, offset, length)` with
/// `length == expected.len()`.
pub(crate) fn match_ascii_buffer(expected: &[u8], buffer: &[u8], offset: usize) -> bool {
    buffer.get(offset..offset + expected.len()) == Some(expected)
}

/// commons-io `IOUtils.read`/`readFully` as a count: fills `buf` from
/// `input` until it is full or the input ends.
pub(crate) fn read_fully(input: &mut dyn Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match input.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(m) => n += m,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

/// commons-io `IOUtils.readRange(input, len)`: up to `len` bytes, fewer at
/// the end of the input.
pub(crate) fn read_range(input: &mut dyn Read, len: usize) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(len.min(8192));
    let mut chunk = [0u8; 8192];
    while out.len() < len {
        let want = chunk.len().min(len - out.len());
        let n = read_fully(input, &mut chunk[..want])?;
        out.extend_from_slice(&chunk[..n]);
        if n < want {
            break;
        }
    }
    Ok(out)
}

/// `EOFException`.
pub(crate) fn eof() -> io::Error {
    io::Error::from(io::ErrorKind::UnexpectedEof)
}

/// `ZipEncodingHelper.getZipEncoding(UTF_8).decode(bytes)`: UTF-8 with
/// each malformed sequence replaced by `?` (Java's `NioZipEncoding` sets
/// `replaceWith("?")` for UTF-8), sequences split as the JDK's decoder
/// splits them.
pub(crate) fn decode_utf8(bytes: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    let charset = Charset::for_name("UTF-8").expect("UTF-8 is always supported");
    let mut decoder = charset
        .new_decoder()
        .expect("UTF-8 has a decoder")
        .replace_with("?");
    let mut out = String::with_capacity(bytes.len());
    decoder.decode(bytes, true, &mut out);
    out
}

/// CRC-32 (`java.util.zip.CRC32`).
pub(crate) fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = flate2::Crc::new();
    crc.update(bytes);
    crc.sum()
}
