// SPDX-License-Identifier: Apache-2.0

//! `DefaultZipContainerDetector`.

use std::io::{self, Read};
use std::sync::Arc;

use tika_commons_compress::archivers::zip::{
    Feature, ZipArchiveInputStream, ZipFile, unsupported_feature,
};
use tika_commons_compress::{archivers, compressors};
use tika_core::detect::Detector;
use tika_core::detect::detect_helper;
use tika_core::io::TikaInputStream;
use tika_core::java::io::InputStream;
use tika_core::metadata::{Metadata, zip};
use tika_core::mime::{APPLICATION_ZIP, MediaType, OCTET_STREAM};
use tika_core::parser::{ParseContext, ParsingIntent};

use super::{
    CompressorConstants, PackageConstants, StreamingDetectContext, ZipContainerDetector,
    zip_container_detectors,
};
use crate::zip_utils::zip_file_helper;
use crate::zip_utils::zip_salvager::{self, is_runtime};

/// `MIN_BUFFER_SIZE`: the prefix read for the archive formats.
pub(crate) const MIN_BUFFER_SIZE: usize = 1024;

/// Some TIFF files look like tar archives (TIKA-2591).
const TIFF_SIGNATURES: [[u8; 4]; 3] = [*b"MM\0\x2a", *b"II\x2a\0", *b"MM\0\x2b"];

pub(crate) fn tiff() -> MediaType {
    MediaType::new("image", "tiff")
}

/// `isZipArchive(type)`.
pub(crate) fn is_zip_archive(t: &MediaType) -> bool {
    *t == PackageConstants::zip() || *t == PackageConstants::jar()
}

fn is_tiff(prefix: &[u8]) -> bool {
    TIFF_SIGNATURES.iter().any(|sig| prefix.starts_with(sig))
}

/// `detectArchiveFormat(prefix, length)`: TIFF, an archive type, or
/// octet-stream.
pub(crate) fn detect_archive_format(prefix: &[u8], length: usize) -> MediaType {
    if is_tiff(prefix) {
        return tiff();
    }
    match archivers::detect(&prefix[..length]) {
        Ok(name) => PackageConstants::get_media_type(name),
        Err(_) => OCTET_STREAM.clone(),
    }
}

/// `detectCompressorFormat(prefix, length)`.
pub(crate) fn detect_compressor_format(prefix: &[u8], length: usize) -> MediaType {
    match compressors::detect(&prefix[..length]) {
        Ok(name) => CompressorConstants::get_media_type(name),
        Err(_) => OCTET_STREAM.clone(),
    }
}

/// How one streaming pass over an archive ended.
pub(crate) enum StreamOutcome {
    Found(MediaType),
    /// a stored entry with a data descriptor, not allowed in this pass
    DataDescriptor,
    /// the end of the entries, or damage: the detectors' final decision
    Done(StreamingDetectContext),
}

/// The `try` of `detectStreaming`: the entries through the detectors. A
/// temp limit reached (unchecked in Java) is an error.
pub(crate) fn stream_once(
    detectors: &[Arc<dyn ZipContainerDetector>],
    input: &mut dyn Read,
    allow_stored_entries: bool,
) -> io::Result<StreamOutcome> {
    let mut detect_context = StreamingDetectContext::new();
    let mut zis = ZipArchiveInputStream::new(input, false, allow_stored_entries);
    let result = (|| -> io::Result<Option<MediaType>> {
        while let Some(zae) = zis.get_next_entry()? {
            for d in detectors {
                if let Some(mt) = d.streaming_detect_update(&zae, &mut zis, &mut detect_context)? {
                    return Ok(Some(mt));
                }
            }
        }
        Ok(None)
    })();
    match result {
        Ok(Some(mt)) => Ok(StreamOutcome::Found(mt)),
        Ok(None) => Ok(StreamOutcome::Done(detect_context)),
        Err(e)
            if !allow_stored_entries
                && unsupported_feature(&e) == Some(Feature::DataDescriptor) =>
        {
            Ok(StreamOutcome::DataDescriptor)
        }
        Err(e) if is_runtime(&e) => Err(e),
        // a truncated zip (EOFException or another IOException)
        Err(_) => Ok(StreamOutcome::Done(detect_context)),
    }
}

/// `finalDetect(detectContext)`: the first final decision, else zip.
pub(crate) fn final_detect(
    detectors: &[Arc<dyn ZipContainerDetector>],
    mut detect_context: StreamingDetectContext,
) -> MediaType {
    detectors
        .iter()
        .find_map(|d| d.streaming_detect_final(&mut detect_context))
        .unwrap_or_else(|| APPLICATION_ZIP.clone())
}

/// `detectStreaming(input, metadata, false)`: the retry for a data
/// descriptor rereads from `tis`'s mark. `hint` sets
/// `zip:detector-data-descriptor-required` when it is needed.
pub(crate) fn detect_streaming(
    detectors: &[Arc<dyn ZipContainerDetector>],
    tis: &mut TikaInputStream,
    metadata: &mut Metadata,
    hint: bool,
) -> io::Result<MediaType> {
    let mut allow_stored_entries = false;
    loop {
        match stream_once(detectors, &mut *tis, allow_stored_entries)? {
            StreamOutcome::Found(mt) => return Ok(mt),
            StreamOutcome::DataDescriptor => {
                if hint {
                    metadata.set_bool(&zip::DETECTOR_DATA_DESCRIPTOR_REQUIRED, true);
                }
                InputStream::reset(tis)?;
                allow_stored_entries = true;
            }
            StreamOutcome::Done(ctx) => return Ok(final_detect(detectors, ctx)),
        }
    }
}

/// `DefaultZipContainerDetector`: archive and compression formats, and
/// for a zip the package type its [`ZipContainerDetector`]s find, from
/// the central directory (salvaged if broken and a parse follows) or else
/// by streaming the entries. The zip it opens is left as the stream's open
/// container (an [`Arc<ZipFile>`]) for the parser.
#[derive(Debug, Clone)]
pub struct DefaultZipContainerDetector {
    static_zip_detectors: Vec<Arc<dyn ZipContainerDetector>>,
}

impl Default for DefaultZipContainerDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl DefaultZipContainerDetector {
    /// The detectors of [`zip_container_detectors`].
    pub fn new() -> Self {
        Self::with_detectors(zip_container_detectors())
    }

    /// `DefaultZipContainerDetector(List<ZipContainerDetector>)`.
    pub fn with_detectors(zip_detectors: Vec<Arc<dyn ZipContainerDetector>>) -> Self {
        DefaultZipContainerDetector {
            static_zip_detectors: zip_detectors,
        }
    }

    /// `getDetectors()`.
    pub fn get_detectors(&self) -> &[Arc<dyn ZipContainerDetector>] {
        &self.static_zip_detectors
    }

    /// `detectZipFormatOnFile(tis, metadata, parseContext)`.
    fn detect_zip_format_on_file(
        &self,
        tis: &mut TikaInputStream,
        metadata: &mut Metadata,
        parse_context: &ParseContext,
    ) -> io::Result<MediaType> {
        let zip_file = match zip_file_helper::open(tis) {
            Ok(z) => {
                metadata.set_bool(&zip::DETECTOR_ZIPFILE_OPENED, true);
                Some(Arc::new(z))
            }
            Err(e) => {
                log::debug!("ZipFile failed to open directly: {e}");
                metadata.set_bool(&zip::DETECTOR_ZIPFILE_OPENED, false);
                // if parsing will follow, salvage for the parser to reuse
                if parse_context.get::<ParsingIntent>() == Some(&ParsingIntent::WillParse) {
                    zip_salvager::try_to_open_zip_file(tis, metadata)?
                } else {
                    None
                }
            }
        };
        if let Some(zip_file) = zip_file {
            // the zip stays open for the parser
            let same = tis
                .open_container::<Arc<ZipFile>>()
                .is_some_and(|c| Arc::ptr_eq(c, &zip_file));
            if tis.get_open_container().is_none() {
                tis.set_open_container(zip_file.clone());
            } else if !same {
                let held = zip_file.clone();
                tis.add_closeable_resource(move || {
                    drop(held);
                    Ok(())
                });
            }
            for zip_detector in &self.static_zip_detectors {
                match zip_detector.detect(&zip_file, tis) {
                    Ok(Some(t)) => return Ok(t),
                    Ok(None) => {}
                    Err(e) if is_runtime(&e) => return Err(e),
                    Err(e) => {
                        log::debug!("Detection failed on ZipFile: {e}");
                        break;
                    }
                }
            }
            // no specific type: a plain zip
            return Ok(APPLICATION_ZIP.clone());
        }
        // no central directory: stream the entries
        log::debug!("Falling back to streaming detection");
        match tis.get_seekable_byte_channel() {
            Ok(channel) => {
                let r = self.detect_streaming_from_channel(&channel, metadata);
                channel.close();
                match r {
                    Err(e) if is_runtime(&e) => Err(e),
                    Err(_) => Ok(APPLICATION_ZIP.clone()),
                    ok => ok,
                }
            }
            Err(_) => Ok(APPLICATION_ZIP.clone()),
        }
    }

    /// `detectStreamingFromChannel(channel, metadata, false)`: each pass
    /// from position 0.
    fn detect_streaming_from_channel(
        &self,
        channel: &tika_core::io::SeekableByteChannel,
        metadata: &mut Metadata,
    ) -> io::Result<MediaType> {
        let mut allow_stored_entries = false;
        loop {
            channel.set_position(0)?;
            let mut input = channel.clone();
            match stream_once(&self.static_zip_detectors, &mut input, allow_stored_entries)? {
                StreamOutcome::Found(mt) => return Ok(mt),
                StreamOutcome::DataDescriptor => {
                    metadata.set_bool(&zip::DETECTOR_DATA_DESCRIPTOR_REQUIRED, true);
                    allow_stored_entries = true;
                }
                StreamOutcome::Done(ctx) => {
                    return Ok(final_detect(&self.static_zip_detectors, ctx));
                }
            }
        }
    }
}

impl Detector for DefaultZipContainerDetector {
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        context: &ParseContext,
    ) -> io::Result<MediaType> {
        let Some(tis) = tis else {
            return Ok(OCTET_STREAM.clone());
        };
        let mut prefix = [0u8; MIN_BUFFER_SIZE];
        let length = tis.peek(&mut prefix)?;
        let t = detect_archive_format(&prefix, length);
        if t == tiff() {
            return Ok(t);
        }
        if is_zip_archive(&t) {
            // truncated content has no central directory to read: stream
            if detect_helper::is_content_truncated_for_detection(metadata) {
                let content_length = detect_helper::get_detection_content_length(metadata);
                tis.mark(if content_length > 0 {
                    content_length as usize
                } else {
                    MIN_BUFFER_SIZE
                });
                let r = detect_streaming(&self.static_zip_detectors, tis, metadata, true);
                let reset = InputStream::reset(tis);
                return reset.and(r);
            }
            return self.detect_zip_format_on_file(tis, metadata, context);
        }
        if t != *OCTET_STREAM {
            return Ok(t);
        }
        Ok(detect_compressor_format(&prefix, length))
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.detect.zip.DefaultZipContainerDetector"
    }
}
