// SPDX-License-Identifier: Apache-2.0

//! `ZipFileHelper`.

use std::io;

use tika_commons_compress::archivers::zip::ZipFile;
use tika_core::io::TikaInputStream;

/// `open(tis, null)`: a [`ZipFile`] over the stream's seekable channel, so
/// content in memory is read without a spill to disk. The zip owns the
/// channel; on failure the channel is closed first. Entry names are UTF-8
/// (`tika-commons-compress` has no other name encoding yet).
pub fn open(tis: &mut TikaInputStream) -> io::Result<ZipFile> {
    let channel = tis.get_seekable_byte_channel()?;
    ZipFile::open(channel.clone()).inspect_err(|_| channel.close())
}
