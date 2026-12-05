// SPDX-License-Identifier: Apache-2.0

//! `ZipSalvager`: opens a zip whose central directory is missing or
//! broken by rebuilding it from the local headers.

use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tika_commons_compress::archivers::zip::{
    Feature, ZipArchiveEntry, ZipArchiveInputStream, ZipArchiveOutputStream, ZipFile,
    unsupported_feature,
};
use tika_core::error::TikaError;
use tika_core::io::{TemporaryResources, TikaInputStream};
use tika_core::java::io::create_temp_file;
use tika_core::metadata::{Metadata, zip};

use super::zip_file_helper;

/// An unchecked exception in Java (`TempLimitReachedException`): not
/// caught where Java catches `IOException`.
pub(crate) fn is_runtime(e: &io::Error) -> bool {
    matches!(
        TikaError::carried_by(e),
        Some(TikaError::TempLimitReached { .. })
    )
}

/// `tis.setOpenContainer(zip)` if there is none, else
/// `tis.addCloseableResource(zip)`.
fn keep_open(tis: &mut TikaInputStream, zip: &Arc<ZipFile>) {
    if tis.get_open_container().is_none() {
        tis.set_open_container(zip.clone());
    } else {
        let held = zip.clone();
        tis.add_closeable_resource(move || {
            drop(held);
            Ok(())
        });
    }
}

/// `tryToOpenZipFile(tis, metadata)`: the zip, opened directly or, if
/// that fails, from a salvaged copy (a temp file deleted when `tis`
/// closes). Sets `zip:detector-zip-file-opened` (and `zip:salvaged`); the
/// zip becomes `tis`'s open container (an [`Arc<ZipFile>`]) if it has
/// none. `Ok(None)` when both fail; `Err` only for a temp limit reached
/// (unchecked in Java).
pub fn try_to_open_zip_file(
    tis: &mut TikaInputStream,
    metadata: &mut Metadata,
) -> io::Result<Option<Arc<ZipFile>>> {
    if let Ok(zip_file) = zip_file_helper::open(tis) {
        metadata.set_bool(&zip::DETECTOR_ZIPFILE_OPENED, true);
        let zip_file = Arc::new(zip_file);
        keep_open(tis, &zip_file);
        return Ok(Some(zip_file));
    }
    log::debug!("ZipFile failed to open directly; attempting to salvage");
    let mut salvaged_path: Option<PathBuf> = None;
    let mut rewind_enabled = false;
    let mut ownership_transferred = false;
    let result = salvage(
        tis,
        metadata,
        &mut salvaged_path,
        &mut rewind_enabled,
        &mut ownership_transferred,
    );
    // finally
    if !ownership_transferred && let Some(p) = &salvaged_path {
        delete_salvaged(tis.temporary_resources(), p);
    }
    match result {
        Ok(zip_file) => Ok(Some(zip_file)),
        Err(e) if is_runtime(&e) => Err(e),
        Err(e) => {
            // corrupt input is the norm here; failing before rewind is
            // even enabled is not bad input
            if !rewind_enabled {
                log::warn!("Cannot salvage: could not prepare the stream for rewind: {e}");
            } else {
                log::debug!("Salvaging failed: {e}");
            }
            metadata.set_bool(&zip::DETECTOR_ZIPFILE_OPENED, false);
            Ok(None)
        }
    }
}

fn salvage(
    tis: &mut TikaInputStream,
    metadata: &mut Metadata,
    salvaged_path: &mut Option<PathBuf>,
    rewind_enabled: &mut bool,
    ownership_transferred: &mut bool,
) -> io::Result<Arc<ZipFile>> {
    let path = create_temp_file(None, "tika-salvaged-", ".zip")?;
    *salvaged_path = Some(path.clone());
    tis.enable_rewind()?;
    *rewind_enabled = true;
    salvage_copy(tis, &path, false)?;
    tis.rewind()?;
    let salvaged_zip = ZipFile::open(File::open(&path)?)?;
    log::debug!("Successfully salvaged ZIP to {}", path.display());
    metadata.set_bool(&zip::DETECTOR_ZIPFILE_OPENED, true);
    metadata.set_bool(&zip::SALVAGED, true);
    // the deletion first, so it runs after the zip is closed (LIFO)
    let tmp = tis.temporary_resources().clone();
    tis.add_closeable_resource(move || {
        delete_salvaged(&tmp, &path);
        Ok(())
    });
    *ownership_transferred = true;
    let salvaged_zip = Arc::new(salvaged_zip);
    keep_open(tis, &salvaged_zip);
    Ok(salvaged_zip)
}

/// Deletes through the stream's resources, so what the copy was charged
/// is given back with it.
fn delete_salvaged(tmp: &TemporaryResources, salvaged_path: &Path) {
    if let Err(e) = tmp.delete_temp_file(salvaged_path) {
        // Java also marks the file deleteOnExit
        log::warn!(
            "Failed to delete salvaged temp file: {}: {e}",
            salvaged_path.display()
        );
    }
}

/// `salvageCopy(tis, salvagedZip, allowStoredEntries)`: streams the broken
/// zip from `tis`'s position and writes a new one, holding every entry
/// that can be read (the last one perhaps truncated), into `salvaged_zip`
/// (charged to `tis`'s temp budget). A data descriptor on a stored entry
/// is retried with support for it, from a rewind of `tis` (so
/// [`TikaInputStream::enable_rewind`] first). Damage is not an error;
/// another unsupported feature or a temp limit reached is.
pub fn salvage_copy(
    tis: &mut TikaInputStream,
    salvaged_zip: &Path,
    allow_stored_entries: bool,
) -> io::Result<()> {
    match copy_once(tis, salvaged_zip, allow_stored_entries) {
        Ok(()) => Ok(()),
        Err(e) => match unsupported_feature(&e) {
            Some(Feature::DataDescriptor) if !allow_stored_entries => {
                // now retry with data descriptor support
                tis.rewind()?;
                salvage_copy(tis, salvaged_zip, true)
            }
            Some(_) => Err(e),
            None if is_runtime(&e) => Err(e),
            None => {
                log::warn!("problem fixing zip: {e}");
                Ok(())
            }
        },
    }
}

/// The try-with-resources body of `salvageCopy`.
fn copy_once(tis: &mut TikaInputStream, salvaged_zip: &Path, allow_stored: bool) -> io::Result<()> {
    let out = tis.new_temp_output_stream(salvaged_zip)?;
    let mut output_stream = ZipArchiveOutputStream::new(out);
    let body = (|| -> io::Result<()> {
        let mut zis = ZipArchiveInputStream::new(&mut *tis, false, allow_stored);
        let zae = zis.get_next_entry()?;
        match process_zae(zae, &mut zis, &mut output_stream) {
            Ok(()) => {}
            Err(e) => match unsupported_feature(&e) {
                // percolate up to allow for retry
                Some(Feature::DataDescriptor) => return Err(e),
                Some(_) => {}
                // ZipException, EOFException
                None if is_zip_or_eof(&e) => {}
                None => return Err(e),
            },
        }
        output_stream.flush()?;
        output_stream.finish()
    })();
    // closing finishes an unfinished archive; a failure there counts only
    // if the body succeeded (Java suppresses it otherwise)
    let close = output_stream
        .close()
        .and_then(|()| output_stream.get_mut().close());
    body.and(close)
}

/// `ZipException` (and its subclasses) or `EOFException`.
fn is_zip_or_eof(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof
    ) && !is_runtime(e)
}

fn process_zae<R: io::Read, W: Write>(
    mut zae: Option<ZipArchiveEntry>,
    zip_archive_input_stream: &mut ZipArchiveInputStream<R>,
    output_stream: &mut ZipArchiveOutputStream<W>,
) -> io::Result<()> {
    while let Some(entry) = zae {
        if !entry.is_directory() && zip_archive_input_stream.can_read_entry_data(&entry) {
            // a new entry with only the name, so bad header values (a
            // CRC) are not carried over
            output_stream.put_archive_entry(entry.get_name())?;
            // this may copy an incomplete stream (truncated contents), but
            // the zip stays intact
            let successfully_copied = match io::copy(zip_archive_input_stream, output_stream) {
                Ok(_) => true,
                Err(e) if is_runtime(&e) => return Err(e),
                // a "Truncated ZIP file"
                Err(_) => false,
            };
            output_stream.flush()?;
            output_stream.close_archive_entry()?;
            if !successfully_copied {
                break;
            }
        }
        zae = zip_archive_input_stream.get_next_entry()?;
    }
    Ok(())
}
