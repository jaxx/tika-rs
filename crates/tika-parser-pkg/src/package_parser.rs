// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.pkg.PackageParser`: the entries of an
//! ar, cpio or tar archive (arj and dump are not ported), each passed to
//! the embedded document extractor.

use std::collections::BTreeSet;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, Mutex};

use tika_commons_compress::archivers::{
    ArchiveEntry, ArchiveInputStream, ArchiveStreamFactory, names,
};
use tika_core::error::TikaError;
use tika_core::extractor::embedded_document_util::{
    get_embedded_document_extractor, record_embedded_stream_exception,
};
use tika_core::io::{TemporaryResources, TikaInputStream};
use tika_core::java::io::ReadInputStream;
use tika_core::metadata::{Metadata, http_headers};
use tika_core::mime::{MediaType, MediaTypeRegistry, OCTET_STREAM};
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{ContentHandler, XhtmlContentHandler};
use tika_parser_zip_commons::detect::PackageConstants;

use crate::abstract_archive_parser::handle_entry_metadata;

/// What a caller may do with each entry before it is parsed (Java's
/// `BiConsumer<ArchiveEntry, Metadata>`).
pub type EntryCallback<'a> = &'a mut dyn FnMut(&ArchiveEntry, &mut Metadata);

/// `PackageParser`.
#[derive(Debug, Clone, Copy, Default)]
pub struct PackageParser;

/// The archive, shared by the loop and the entry stream it lends out.
type SharedArchive = Arc<Mutex<Box<dyn ArchiveInputStream>>>;

/// `CloseShieldInputStream.wrap(archive)`: the current entry's data.
struct EntryStream(SharedArchive);

impl Read for EntryStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0
            .lock()
            .map_err(|_| io::Error::other("archive lock poisoned"))?
            .read(buf)
    }
}

impl PackageParser {
    /// `parse(tis, handler, metadata, context, entryCallback)`.
    pub fn parse_with_callback(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
        entry_callback: Option<EntryCallback<'_>>,
    ) -> Result<(), TikaError> {
        tis.set_close_shield();
        let result = Self::do_parse(tis, handler, metadata, context, entry_callback);
        tis.remove_close_shield();
        result
    }

    fn do_parse(
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
        mut entry_callback: Option<EntryCallback<'_>>,
    ) -> Result<(), TikaError> {
        let ais = Self::create_archive_input_stream(tis, context)?;
        update_media_type(ais.name(), metadata);
        let archive: SharedArchive = Arc::new(Mutex::new(ais));
        let extractor = get_embedded_document_extractor(context);
        let mut stream_exceptions = Vec::new();
        let result = {
            let mut xhtml = XhtmlContentHandler::with_context(handler, metadata, Some(context));
            xhtml.start_document()?;
            let mut run = || -> Result<(), TikaError> {
                loop {
                    let entry = lock(&archive)?.get_next_entry()?;
                    let Some(entry) = entry else {
                        return Ok(());
                    };
                    if entry.is_directory() {
                        continue;
                    }
                    let can_read = lock(&archive)?.can_read_entry_data(&entry);
                    if can_read {
                        let mut entrydata = handle_entry_metadata(
                            Some(entry.get_name()),
                            None,
                            entry.get_last_modified_date(),
                            Some(entry.get_size()),
                            &mut xhtml,
                            context,
                        )?;
                        if let Some(callback) = entry_callback.as_mut() {
                            callback(&entry, &mut entrydata);
                        }
                        if extractor.should_parse_embedded(&entrydata, context)? {
                            let tmp = TemporaryResources::new();
                            let result = {
                                let mut entry_tis = TikaInputStream::from_stream(
                                    ReadInputStream(EntryStream(Arc::clone(&archive))),
                                    Some(tmp.clone()),
                                    Some(&entrydata),
                                );
                                extractor.parse_embedded(
                                    &mut entry_tis,
                                    &mut xhtml,
                                    &mut entrydata,
                                    context,
                                    true,
                                )
                            };
                            let _ = tmp.dispose();
                            result?;
                        }
                    } else {
                        let name = entry.get_name();
                        stream_exceptions.push(TikaError::tika(format!(
                            "Can't read archive stream ({name})"
                        )));
                        if !name.is_empty() {
                            xhtml.element("p", name)?;
                        }
                    }
                }
            };
            let result = run();
            // finally: ais.close(); xhtml.endDocument()
            let end = xhtml.end_document();
            result.and(end)
        };
        // Java records these as they happen; no ported format has entries
        // it cannot read
        for e in &stream_exceptions {
            record_embedded_stream_exception(e, metadata, Some(context));
        }
        result
    }

    /// `createArchiveInputStream(tis, context)`: the context's
    /// `ArchiveStreamFactory` (default: platform encoding) over the
    /// document, detecting the format. The archive reads a channel over
    /// the document (its entries' streams must outlive this borrow of
    /// `tis`), from where `tis` is.
    fn create_archive_input_stream(
        tis: &mut TikaInputStream,
        context: &ParseContext,
    ) -> Result<Box<dyn ArchiveInputStream>, TikaError> {
        let factory = context
            .get::<ArchiveStreamFactory>()
            .cloned()
            .unwrap_or_default();
        let mut head = [0u8; 512];
        let n = tis.peek(&mut head)?;
        let position = tis.get_position();
        let mut channel = tis.get_seekable_byte_channel()?;
        channel.seek(SeekFrom::Start(position.max(0) as u64))?;
        factory
            .create_archive_input_stream_detecting(&head[..n], channel)
            .map_err(|e| TikaError::tika("Unable to unpack document stream").with_source(e))
    }
}

fn lock(
    archive: &SharedArchive,
) -> Result<std::sync::MutexGuard<'_, Box<dyn ArchiveInputStream>>, TikaError> {
    archive
        .lock()
        .map_err(|_| TikaError::from(io::Error::other("archive lock poisoned")))
}

/// `getMediaType(ais)`: the type of the archive stream's class.
fn get_media_type(name: &str) -> MediaType {
    match name {
        names::AR => PackageConstants::ar(),
        names::ARJ => PackageConstants::arj(),
        names::CPIO => PackageConstants::cpio(),
        names::DUMP => PackageConstants::dump(),
        names::TAR => PackageConstants::tar(),
        _ => OCTET_STREAM.clone(),
    }
}

/// `updateMediaType(ais, metadata)`: the archive's type, unless the
/// incoming type is a tar specialization (gtar, a comic book tar) and
/// this is tar.
fn update_media_type(name: &str, metadata: &mut Metadata) {
    let type_ = get_media_type(name);
    if type_ == *OCTET_STREAM {
        return;
    }
    let Some(incoming) = metadata.get(&http_headers::CONTENT_TYPE) else {
        metadata.set(&http_headers::CONTENT_TYPE, type_.as_str());
        return;
    };
    let Some(incoming_media_type) = MediaType::parse(incoming) else {
        metadata.set(&http_headers::CONTENT_TYPE, type_.as_str());
        return;
    };
    // keep a tar specialization (gtar, a comic book tar)
    let registry = MediaTypeRegistry::get_default_registry();
    let tar = PackageConstants::tar();
    if !(type_ == tar
        && registry
            .is_specialization_of(&registry.normalize(&incoming_media_type.base_type()), &tar))
    {
        metadata.set(&http_headers::CONTENT_TYPE, type_.as_str());
    }
}

impl Parser for PackageParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        [
            PackageConstants::ar(),
            PackageConstants::arj(),
            PackageConstants::cpio(),
            PackageConstants::dump(),
            PackageConstants::tar(),
        ]
        .into_iter()
        .collect()
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        self.parse_with_callback(tis, handler, metadata, context, None)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.pkg.PackageParser"
    }
}
