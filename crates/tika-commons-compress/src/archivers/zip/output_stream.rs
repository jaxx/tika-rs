// SPDX-License-Identifier: Apache-2.0

//! `ZipArchiveOutputStream` over a non-seekable stream, as `ZipSalvager`
//! uses it: deflated entries (the default method), names in UTF-8 with
//! the language encoding flag, sizes and CRC in data descriptors, and
//! `Zip64Mode.AsNeeded`.

use std::io::{self, Write};
use std::time::SystemTime;

use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};

use super::{
    CFH_SIG, DD_SIG, EOCD_SIG, LFH_SIG, ZIP64_EOCD_LOC_SIG, ZIP64_EOCD_SIG, zip_exception,
};

/// `ZipConstants.DATA_DESCRIPTOR_MIN_VERSION`.
const DATA_DESCRIPTOR_MIN_VERSION: u16 = 20;
/// `ZipConstants.ZIP64_MIN_VERSION`.
const ZIP64_MIN_VERSION: u16 = 45;
/// `GeneralPurposeBit`: data descriptor and UTF-8 names.
const FLAGS: u16 = 0x0008 | 0x0800;
const ZIP32_MAX: u64 = 0xFFFF_FFFF;

/// One entry written, for the central directory.
struct Written {
    name: Vec<u8>,
    dos_time: u32,
    crc: u32,
    compressed_size: u64,
    size: u64,
    local_header_offset: u64,
}

/// The entry being written.
struct Current {
    encoder: DeflateEncoder<Vec<u8>>,
    crc: Crc,
    size: u64,
    written: Written,
}

/// `new ZipArchiveOutputStream(out)` where `out` is not a file or channel.
/// [`Write`] writes the current entry's data.
pub struct ZipArchiveOutputStream<W: Write> {
    out: W,
    written: u64,
    entries: Vec<Written>,
    current: Option<Current>,
    finished: bool,
}

impl<W: Write> ZipArchiveOutputStream<W> {
    pub fn new(out: W) -> Self {
        ZipArchiveOutputStream {
            out,
            written: 0,
            entries: Vec::new(),
            current: None,
            finished: false,
        }
    }

    fn write_out(&mut self, b: &[u8]) -> io::Result<()> {
        self.out.write_all(b)?;
        self.written += b.len() as u64;
        Ok(())
    }

    /// `putArchiveEntry(new ZipArchiveEntry(name))`: closes any open entry
    /// and writes the local header (the entry's time is now).
    pub fn put_archive_entry(&mut self, name: &str) -> io::Result<()> {
        if self.finished {
            return Err(io::Error::other("Stream has already been finished"));
        }
        if self.current.is_some() {
            self.close_archive_entry()?;
        }
        let name = name.as_bytes().to_vec();
        let dos_time = dos_time_now();
        let mut lfh = Vec::with_capacity(30 + name.len());
        lfh.extend_from_slice(&LFH_SIG.to_le_bytes());
        lfh.extend_from_slice(&DATA_DESCRIPTOR_MIN_VERSION.to_le_bytes());
        lfh.extend_from_slice(&FLAGS.to_le_bytes());
        lfh.extend_from_slice(&(super::DEFLATED as u16).to_le_bytes());
        lfh.extend_from_slice(&dos_time.to_le_bytes());
        // CRC and sizes follow in the data descriptor
        lfh.extend_from_slice(&[0u8; 12]);
        lfh.extend_from_slice(&(name.len() as u16).to_le_bytes());
        lfh.extend_from_slice(&0u16.to_le_bytes());
        lfh.extend_from_slice(&name);
        let local_header_offset = self.written;
        self.write_out(&lfh)?;
        self.current = Some(Current {
            encoder: DeflateEncoder::new(Vec::new(), Compression::default()),
            crc: Crc::new(),
            size: 0,
            written: Written {
                name,
                dos_time,
                crc: 0,
                compressed_size: 0,
                size: 0,
                local_header_offset,
            },
        });
        Ok(())
    }

    /// Moves compressed bytes from the encoder to the output.
    fn drain(&mut self) -> io::Result<()> {
        let Some(current) = self.current.as_mut() else {
            return Ok(());
        };
        let bytes = std::mem::take(current.encoder.get_mut());
        current.written.compressed_size += bytes.len() as u64;
        self.write_out(&bytes)
    }

    /// `closeArchiveEntry()`: ends the deflate data and writes the data
    /// descriptor. An entry over 4 GiB is a `Zip64RequiredException`: its
    /// local header, written before the size was known, has no zip64
    /// field.
    pub fn close_archive_entry(&mut self) -> io::Result<()> {
        let Some(mut current) = self.current.take() else {
            return Err(io::Error::other("No current entry to close"));
        };
        current.encoder.try_finish()?;
        let rest = std::mem::take(current.encoder.get_mut());
        current.written.compressed_size += rest.len() as u64;
        self.write_out(&rest)?;
        current.written.crc = current.crc.sum();
        current.written.size = current.size;
        let w = current.written;
        if w.size > ZIP32_MAX || w.compressed_size > ZIP32_MAX {
            return Err(zip_exception(format!(
                "{}'s size exceeds the limit of 4GByte.",
                String::from_utf8_lossy(&w.name)
            )));
        }
        let mut dd = Vec::with_capacity(16);
        dd.extend_from_slice(&DD_SIG.to_le_bytes());
        dd.extend_from_slice(&w.crc.to_le_bytes());
        dd.extend_from_slice(&(w.compressed_size as u32).to_le_bytes());
        dd.extend_from_slice(&(w.size as u32).to_le_bytes());
        self.write_out(&dd)?;
        self.entries.push(w);
        Ok(())
    }

    /// `finish()`: the central directory and the end records (zip64 ones
    /// where a count or offset does not fit).
    pub fn finish(&mut self) -> io::Result<()> {
        if self.finished {
            return Err(io::Error::other("This archive has already been finished"));
        }
        if self.current.is_some() {
            return Err(io::Error::other("This archive contains unclosed entries."));
        }
        let cd_start = self.written;
        let entries = std::mem::take(&mut self.entries);
        for e in &entries {
            let needs_zip64 = e.local_header_offset >= ZIP32_MAX;
            let mut extra = Vec::new();
            if needs_zip64 {
                extra.extend_from_slice(&1u16.to_le_bytes());
                extra.extend_from_slice(&8u16.to_le_bytes());
                extra.extend_from_slice(&e.local_header_offset.to_le_bytes());
            }
            let version = if needs_zip64 {
                ZIP64_MIN_VERSION
            } else {
                DATA_DESCRIPTOR_MIN_VERSION
            };
            let mut cfh = Vec::with_capacity(46 + e.name.len() + extra.len());
            cfh.extend_from_slice(&CFH_SIG.to_le_bytes());
            // made by: FAT
            cfh.extend_from_slice(&version.to_le_bytes());
            cfh.extend_from_slice(&version.to_le_bytes());
            cfh.extend_from_slice(&FLAGS.to_le_bytes());
            cfh.extend_from_slice(&(super::DEFLATED as u16).to_le_bytes());
            cfh.extend_from_slice(&e.dos_time.to_le_bytes());
            cfh.extend_from_slice(&e.crc.to_le_bytes());
            cfh.extend_from_slice(&(e.compressed_size as u32).to_le_bytes());
            cfh.extend_from_slice(&(e.size as u32).to_le_bytes());
            cfh.extend_from_slice(&(e.name.len() as u16).to_le_bytes());
            cfh.extend_from_slice(&(extra.len() as u16).to_le_bytes());
            // comment length, disk, internal and external attributes
            cfh.extend_from_slice(&[0u8; 10]);
            let offset = if needs_zip64 {
                ZIP32_MAX as u32
            } else {
                e.local_header_offset as u32
            };
            cfh.extend_from_slice(&offset.to_le_bytes());
            cfh.extend_from_slice(&e.name);
            cfh.extend_from_slice(&extra);
            self.write_out(&cfh)?;
        }
        let cd_length = self.written - cd_start;
        let count = entries.len() as u64;
        if count >= 0xFFFF || cd_start >= ZIP32_MAX || cd_length >= ZIP32_MAX {
            let eocd64_offset = self.written;
            let mut r = Vec::with_capacity(56 + 20);
            r.extend_from_slice(&ZIP64_EOCD_SIG.to_le_bytes());
            r.extend_from_slice(&44u64.to_le_bytes());
            r.extend_from_slice(&ZIP64_MIN_VERSION.to_le_bytes());
            r.extend_from_slice(&ZIP64_MIN_VERSION.to_le_bytes());
            r.extend_from_slice(&[0u8; 8]);
            r.extend_from_slice(&count.to_le_bytes());
            r.extend_from_slice(&count.to_le_bytes());
            r.extend_from_slice(&cd_length.to_le_bytes());
            r.extend_from_slice(&cd_start.to_le_bytes());
            r.extend_from_slice(&ZIP64_EOCD_LOC_SIG.to_le_bytes());
            r.extend_from_slice(&0u32.to_le_bytes());
            r.extend_from_slice(&eocd64_offset.to_le_bytes());
            r.extend_from_slice(&1u32.to_le_bytes());
            self.write_out(&r)?;
        }
        let mut eocd = Vec::with_capacity(22);
        eocd.extend_from_slice(&EOCD_SIG.to_le_bytes());
        eocd.extend_from_slice(&[0u8; 4]);
        let count16 = count.min(0xFFFF) as u16;
        eocd.extend_from_slice(&count16.to_le_bytes());
        eocd.extend_from_slice(&count16.to_le_bytes());
        eocd.extend_from_slice(&(cd_length.min(ZIP32_MAX) as u32).to_le_bytes());
        eocd.extend_from_slice(&(cd_start.min(ZIP32_MAX) as u32).to_le_bytes());
        eocd.extend_from_slice(&0u16.to_le_bytes());
        self.write_out(&eocd)?;
        self.out.flush()?;
        self.finished = true;
        Ok(())
    }

    /// `close()`: finishes the archive if that was not done.
    pub fn close(&mut self) -> io::Result<()> {
        if !self.finished {
            if self.current.is_some() {
                self.close_archive_entry()?;
            }
            self.finish()?;
        }
        Ok(())
    }

    /// The output stream written to.
    pub fn get_mut(&mut self) -> &mut W {
        &mut self.out
    }
}

impl<W: Write> Write for ZipArchiveOutputStream<W> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let current = self
            .current
            .as_mut()
            .ok_or_else(|| io::Error::other("No current entry"))?;
        current.encoder.write_all(b)?;
        current.crc.update(b);
        current.size += b.len() as u64;
        if current.encoder.get_ref().len() >= 8192 {
            self.drain()?;
        }
        Ok(b.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.drain()?;
        self.out.flush()
    }
}

/// `ZipUtil.toDosTime(System.currentTimeMillis())` (UTC here; Java uses
/// the local time zone).
fn dos_time_now() -> u32 {
    let secs = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    if y < 1980 {
        // DOSTIME_BEFORE_1980
        return (1 << 21) | (1 << 16);
    }
    let (hh, mm, ss) = (rem / 3600, (rem / 60) % 60, rem % 60);
    (((y - 1980) as u32) << 25)
        | ((m as u32) << 21)
        | ((d as u32) << 16)
        | ((hh as u32) << 11)
        | ((mm as u32) << 5)
        | ((ss as u32) >> 1)
}

/// Days since 1970-01-01 to (year, month, day), proleptic Gregorian.
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}
