// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io.EndianUtils`: little/big/middle-endian
//! numbers from streams and byte slices.
//!
//! Return types are the exact Rust types for what Java widens: `UShort` →
//! `u16` (Java `int`), `UInt` → `u32` (Java `long`), `UByte` → `u8` (Java
//! `short`). Stream readers consume every byte they need before checking
//! for end of stream, as Java does; slice getters panic on a short slice
//! (Java `ArrayIndexOutOfBoundsException`).

use crate::error::{Result, TikaError};
use crate::java::io::InputStream;

const LONG_SIZE: usize = 8;

/// Read `N` bytes via `read()`; any missing byte is a buffer underrun.
fn read_bytes<const N: usize, S: InputStream + ?Sized>(stream: &mut S) -> Result<[u8; N]> {
    let mut got = [None; N];
    for g in &mut got {
        *g = stream.read_byte()?;
    }
    let mut out = [0u8; N];
    for (o, g) in out.iter_mut().zip(got) {
        *o = g.ok_or_else(TikaError::buffer_underrun)?;
    }
    Ok(out)
}

pub fn read_short_le<S: InputStream + ?Sized>(stream: &mut S) -> Result<i16> {
    Ok(i16::from_le_bytes(read_bytes(stream)?))
}
pub fn read_short_be<S: InputStream + ?Sized>(stream: &mut S) -> Result<i16> {
    Ok(i16::from_be_bytes(read_bytes(stream)?))
}
pub fn read_ushort_le<S: InputStream + ?Sized>(stream: &mut S) -> Result<u16> {
    Ok(u16::from_le_bytes(read_bytes(stream)?))
}
pub fn read_ushort_be<S: InputStream + ?Sized>(stream: &mut S) -> Result<u16> {
    Ok(u16::from_be_bytes(read_bytes(stream)?))
}
pub fn read_uint_le<S: InputStream + ?Sized>(stream: &mut S) -> Result<u32> {
    Ok(u32::from_le_bytes(read_bytes(stream)?))
}
pub fn read_uint_be<S: InputStream + ?Sized>(stream: &mut S) -> Result<u32> {
    Ok(u32::from_be_bytes(read_bytes(stream)?))
}
pub fn read_int_le<S: InputStream + ?Sized>(stream: &mut S) -> Result<i32> {
    Ok(i32::from_le_bytes(read_bytes(stream)?))
}
pub fn read_int_be<S: InputStream + ?Sized>(stream: &mut S) -> Result<i32> {
    Ok(i32::from_be_bytes(read_bytes(stream)?))
}

/// Middle-endian ("PDP-11") int: bytes `b a d c` encode `0xabcd`.
pub fn read_int_me<S: InputStream + ?Sized>(stream: &mut S) -> Result<i32> {
    let [c1, c2, c3, c4] = read_bytes(stream)?;
    Ok(i32::from_be_bytes([c2, c1, c4, c3]))
}

pub fn read_long_le<S: InputStream + ?Sized>(stream: &mut S) -> Result<i64> {
    Ok(i64::from_le_bytes(read_bytes(stream)?))
}
pub fn read_long_be<S: InputStream + ?Sized>(stream: &mut S) -> Result<i64> {
    Ok(i64::from_be_bytes(read_bytes(stream)?))
}

/// 7-bit continuation encoding, high bit set = more bytes follow. Java
/// quirk kept: at most 6 bytes are used; a 7th is read and dropped.
pub fn read_ue7<S: InputStream + ?Sized>(stream: &mut S) -> Result<i64> {
    let mut v: i64 = 0;
    let max = 6;
    let mut read = 0;
    let mut i;
    loop {
        i = stream.read_byte()?;
        let Some(b) = i else { break };
        let within = read < max;
        read += 1;
        if !within {
            break;
        }
        v <<= 7;
        if b & 128 == 128 {
            // continues
            v += i64::from(b & 127);
        } else {
            // last value
            v += i64::from(b);
            break;
        }
    }
    if i.is_none() {
        return Err(TikaError::Io(std::io::Error::other(
            "Buffer underun; expected one more byte",
        )));
    }
    Ok(v)
}

fn arr<const N: usize>(data: &[u8], offset: usize) -> [u8; N] {
    data[offset..offset + N].try_into().expect("N bytes")
}

pub fn get_short_le(data: &[u8], offset: usize) -> i16 {
    i16::from_le_bytes(arr(data, offset))
}
pub fn get_ushort_le(data: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(arr(data, offset))
}
pub fn get_short_be(data: &[u8], offset: usize) -> i16 {
    i16::from_be_bytes(arr(data, offset))
}
pub fn get_ushort_be(data: &[u8], offset: usize) -> u16 {
    u16::from_be_bytes(arr(data, offset))
}
pub fn get_int_le(data: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes(arr(data, offset))
}
pub fn get_int_be(data: &[u8], offset: usize) -> i32 {
    i32::from_be_bytes(arr(data, offset))
}
pub fn get_uint_le(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(arr(data, offset))
}
pub fn get_uint_be(data: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes(arr(data, offset))
}
pub fn get_long_le(data: &[u8], offset: usize) -> i64 {
    i64::from_le_bytes(arr::<LONG_SIZE>(data, offset))
}
/// Java `ubyteToInt` is `b & 0xFF`: a no-op on `u8`.
pub fn get_ubyte(data: &[u8], offset: usize) -> u8 {
    data[offset]
}
