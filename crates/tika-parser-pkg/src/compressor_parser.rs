// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.pkg.CompressorParser` and
//! `CompressorParserOptions`: a compressed stream's one document, passed
//! to the embedded document extractor.

use std::collections::BTreeSet;
use std::io::{Seek, SeekFrom};
use std::sync::Arc;

use tika_commons_compress::compressors::{
    self, CompressorException, CompressorInputStream, CompressorStreamFactory, names,
};
use tika_core::error::TikaError;
use tika_core::extractor::embedded_document_util::get_embedded_document_extractor;
use tika_core::io::TikaInputStream;
use tika_core::java::io::ReadInputStream;
use tika_core::java::time::Instant;
use tika_core::metadata::tika_core_properties as tcp;
use tika_core::metadata::{Metadata, file_system, http_headers};
use tika_core::mime::MediaType;
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{ContentHandler, XhtmlContentHandler};
use tika_core::utils::tika_dates;
use tika_parser_zip_commons::detect::CompressorConstants;

/// `CompressorParserOptions`: per-document choices, from the
/// `ParseContext` (as `Arc<dyn CompressorParserOptions>`).
pub trait CompressorParserOptions: Send + Sync {
    /// `decompressConcatenated(metadata)`: read past the first member.
    fn decompress_concatenated(&self, metadata: &Metadata) -> bool;
}

/// `CompressorParser.Config`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompressorParserConfig {
    /// `memoryLimitInKb` (100000): for Z, LZMA and XZ.
    pub memory_limit_in_kb: i32,
    /// `decompressConcatenated` (false).
    pub decompress_concatenated: bool,
}

impl Default for CompressorParserConfig {
    fn default() -> Self {
        CompressorParserConfig {
            memory_limit_in_kb: 100_000,
            decompress_concatenated: false,
        }
    }
}

/// `CompressorParser`.
#[derive(Debug, Clone, Default)]
pub struct CompressorParser {
    default_config: CompressorParserConfig,
}

/// pack200 archives start with the 4-byte magic 0xCAFED00D
const PACK200_MAGIC: [u8; 4] = [0xCA, 0xFE, 0xD0, 0x0D];

fn media(name: &str) -> MediaType {
    CompressorConstants::get_media_type(name)
}

/// `MIMES_TO_NAME`: the compressor names by media type string.
fn mimes_to_name(mime: &str) -> Option<&'static str> {
    [
        names::BZIP2,
        names::GZIP,
        names::LZ4_FRAMED,
        names::LZ4_BLOCK,
        names::XZ,
        names::PACK200,
        names::SNAPPY_FRAMED,
        names::DEFLATE,
        names::Z,
        names::LZMA,
        names::BROTLI,
        names::ZSTANDARD,
    ]
    .into_iter()
    .find(|name| media(name).to_string() == mime)
}

impl CompressorParser {
    pub fn new(config: CompressorParserConfig) -> Self {
        CompressorParser {
            default_config: config,
        }
    }

    /// `getDefaultConfig()`.
    pub fn get_default_config(&self) -> CompressorParserConfig {
        self.default_config
    }

    /// `getMediaType(cis)`: the type of the stream class detection made.
    fn get_media_type(stream: &CompressorInputStream) -> MediaType {
        match stream.name() {
            names::BZIP2
            | names::GZIP
            | names::XZ
            | names::DEFLATE
            | names::Z
            | names::PACK200
            | names::SNAPPY_FRAMED
            | names::LZMA => media(stream.name()),
            _ => tika_core::mime::OCTET_STREAM.clone(),
        }
    }

    fn create(
        &self,
        tis: &mut TikaInputStream,
        metadata: &mut Metadata,
        context: &ParseContext,
    ) -> Result<CompressorInputStream, TikaError> {
        let concatenated = match context.get::<Arc<dyn CompressorParserOptions>>() {
            Some(options) => options.decompress_concatenated(metadata),
            None => self.default_config.decompress_concatenated,
        };
        let factory =
            CompressorStreamFactory::new(concatenated, self.default_config.memory_limit_in_kb);
        // if we've already identified it via autodetect, trust that
        let name = metadata
            .get(&http_headers::CONTENT_TYPE)
            .and_then(mimes_to_name);
        let mut pack200 = name == Some(names::PACK200);
        if name.is_none() {
            // No content-type hint: peek to see whether this is pack200
            let mut sig = [0u8; 4];
            pack200 = tis
                .peek(&mut sig)
                .is_ok_and(|n| n == 4 && sig == PACK200_MAGIC);
        }
        // The compressor reads the document from a channel over it (the
        // stream must outlive this borrow of `tis`), from where `tis` is.
        let position = tis.get_position();
        let mut channel = tis.get_seekable_byte_channel()?;
        channel.seek(SeekFrom::Start(position.max(0) as u64))?;
        let failed = |e: CompressorException| {
            if e.is_memory_limit() {
                return TikaError::memory_limit(e.message());
            }
            TikaError::tika("Unable to uncompress document stream").with_source(e)
        };
        if pack200 {
            let cis = factory
                .create_compressor_input_stream(names::PACK200, channel)
                .map_err(failed)?;
            if name.is_none() {
                metadata.set(&http_headers::CONTENT_TYPE, media(names::PACK200).as_str());
            }
            Ok(cis)
        } else if let Some(name) = name {
            factory
                .create_compressor_input_stream(name, channel)
                .map_err(failed)
        } else {
            let mut head = [0u8; 12];
            let n = tis.peek(&mut head)?;
            let detected =
                compressors::detect(&head[..n]).map_err(|e| failed_detect(e.to_string()))?;
            let cis = factory
                .create_compressor_input_stream(detected, channel)
                .map_err(failed)?;
            let type_ = Self::get_media_type(&cis);
            if type_ != *tika_core::mime::OCTET_STREAM {
                metadata.set(&http_headers::CONTENT_TYPE, type_.as_str());
            }
            Ok(cis)
        }
    }
}

/// `CompressorStreamFactory.detect` failing inside
/// `createCompressorInputStream(in)`: a `CompressorException`.
fn failed_detect(message: String) -> TikaError {
    TikaError::tika("Unable to uncompress document stream")
        .with_source(std::io::Error::other(message))
}

/// `extractGzipMetadata(gzcis, metadata)`: MTIME (0 is none) and FNAME;
/// whether a name was found.
fn extract_gzip_metadata(cis: &CompressorInputStream, metadata: &mut Metadata) -> bool {
    let Some(parameters) = cis.gzip_meta_data() else {
        return false;
    };
    let mtime = parameters.modification_time();
    if mtime != 0
        && let Some(instant) = Instant::of_epoch_second(mtime)
        && tika_dates::in_year_bounds(instant)
    {
        metadata.set_date(&file_system::MODIFIED, instant);
    }
    if let Some(name) = parameters.file_name().filter(|n| !is_blank(n)) {
        metadata.set(&tcp::INTERNAL_PATH, name);
        metadata.set(&tcp::RESOURCE_NAME_KEY, name);
        return true;
    }
    //TODO: OS, comment
    false
}

/// commons-lang `StringUtils.isBlank`.
fn is_blank(s: &str) -> bool {
    s.chars().all(char::is_whitespace)
}

/// `setName(parentMetadata, metadata)`: the parent's name without its
/// compression suffix.
fn set_name(parent: &Metadata, metadata: &mut Metadata) {
    let Some(name) = parent.get(&tcp::RESOURCE_NAME_KEY) else {
        return;
    };
    //if parent's name is blank stop now
    if is_blank(name) {
        return;
    }
    let mut name = commons_io_get_name(name).to_string();
    if name.ends_with(".tgz") || name.ends_with(".tbz") || name.ends_with(".tbz2") {
        let dot = name.rfind('.').expect("has a suffix");
        name = format!("{}.tar", &name[..dot]);
    } else if [".bz", ".gz", ".bz2", ".xz", ".zlib", ".pack", ".br"]
        .iter()
        .any(|s| name.ends_with(s))
    {
        let dot = name.rfind('.').expect("has a suffix");
        name.truncate(dot);
    } else if !name.is_empty() {
        name = compressors::gzip::get_uncompressed_file_name(&name);
    }
    metadata.set(&tcp::RESOURCE_NAME_KEY, name.as_str());
}

/// The document inside: its name and time, and the extractor's parse.
fn parse_body(
    xhtml: &mut XhtmlContentHandler<'_, '_>,
    cis: &mut Option<CompressorInputStream>,
    parent: &Metadata,
    context: &mut ParseContext,
) -> Result<(), TikaError> {
    let mut entrydata = Metadata::new_instance(Some(context));
    let found_name = extract_gzip_metadata(cis.as_ref().expect("open"), &mut entrydata);
    if !found_name {
        set_name(parent, &mut entrydata);
    }
    // Use the delegate parser to parse the compressed document
    let extractor = get_embedded_document_extractor(context);
    if extractor.should_parse_embedded(&entrydata, context)? {
        let stream = cis.take().expect("open");
        let mut inner = TikaInputStream::get(ReadInputStream(stream));
        extractor.parse_embedded(&mut inner, xhtml, &mut entrydata, context, true)?;
    }
    Ok(())
}

/// commons-io `FilenameUtils.getName`: after the last `/` or `\`.
fn commons_io_get_name(name: &str) -> &str {
    match name.rfind(['/', '\\']) {
        Some(i) => &name[i + 1..],
        None => name,
    }
}

impl Parser for CompressorParser {
    /// `SUPPORTED_TYPES`: brotli included (Java finds `dec` on the class
    /// path), zstd not (tika-app ships without zstd-jni).
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        [
            MediaType::new("application", "x-bzip"),
            media(names::BZIP2),
            media(names::DEFLATE64),
            media(names::GZIP),
            MediaType::new("application", "x-gzip"),
            media(names::LZ4_FRAMED),
            media(names::Z),
            media(names::XZ),
            media(names::PACK200),
            media(names::SNAPPY_FRAMED),
            media(names::DEFLATE),
            media(names::LZMA),
            media(names::BROTLI),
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
        // the compression stream is closed at the end, the document
        // stream is not
        tis.set_close_shield();
        let cis = match self.create(tis, metadata, context) {
            Ok(cis) => cis,
            Err(e) => {
                tis.remove_close_shield();
                return Err(e);
            }
        };
        let mut cis = Some(cis);
        let mut xhtml = XhtmlContentHandler::with_context(handler, metadata, Some(context));
        //inside the try: a handler that throws from startDocument() must
        //still release cis and the shield
        let result = xhtml
            .start_document()
            .and_then(|()| parse_body(&mut xhtml, &mut cis, metadata, context));
        // cis.close(), then the shield; a stuck shield makes the caller's
        // close a no-op
        drop(cis);
        tis.remove_close_shield();
        result?;
        xhtml.end_document()
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.pkg.CompressorParser"
    }
}
