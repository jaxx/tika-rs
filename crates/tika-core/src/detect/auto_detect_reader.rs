// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.AutoDetectReader`.

use std::io;

use crate::detect::encoding_detector::EncodingDetector;
use crate::detect::{BomDetector, DefaultEncodingDetector, MetadataCharsetDetector};
use crate::error::TikaError;
use crate::io::TikaInputStream;
use crate::java::io::{InputStreamReader, Reader};
use crate::java::nio::charset::Charset;
use crate::metadata::{Metadata, tika_core_properties};
use crate::parser::ParseContext;

/// `AutoDetectReader`: a reader over a stream in the charset an
/// [`EncodingDetector`] finds, the stream positioned past any BOM that
/// does not belong to it, and a leading U+FEFF dropped.
pub struct AutoDetectReader<'a> {
    reader: InputStreamReader<&'a mut TikaInputStream>,
    charset: Charset,
}

impl std::fmt::Debug for AutoDetectReader<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AutoDetectReader")
            .field("charset", &self.charset)
            .finish_non_exhaustive()
    }
}

impl<'a> AutoDetectReader<'a> {
    /// `new AutoDetectReader(stream, metadata, encodingDetector)`.
    ///
    /// Java can decode every charset; a detected charset with no ported
    /// decoder is an error here (`UnsupportedEncodingException`).
    pub fn new(
        tis: &'a mut TikaInputStream,
        metadata: &mut Metadata,
        encoding_detector: &dyn EncodingDetector,
    ) -> Result<Self, TikaError> {
        let charset = detect(tis, metadata, encoding_detector)?;
        BomDetector::skip_foreign_bom(tis, charset)?;
        let mut reader =
            InputStreamReader::new(tis, charset).ok_or_else(|| TikaError::Runtime {
                class_name: "java.io.UnsupportedEncodingException",
                message: charset.name().to_string(),
            })?;
        // TIKA-240: drop the BOM if present
        if reader.peek_char()? == Some('\u{FEFF}') {
            reader.next_char()?;
        }
        Ok(AutoDetectReader {
            reader,
            charset: charset.jdk_charset(),
        })
    }

    /// `new AutoDetectReader(stream, metadata)`: the default detector
    /// (tika-core's BOM and metadata-charset detectors).
    pub fn with_default_detector(
        tis: &'a mut TikaInputStream,
        metadata: &mut Metadata,
    ) -> Result<Self, TikaError> {
        Self::new(tis, metadata, &DefaultEncodingDetector::new())
    }

    /// The charset the text decodes as, one [`Charset::for_name`] resolves:
    /// for a browser-patched charset its JDK base (the patched name is in
    /// `tk:decoded-charset`).
    pub fn get_charset(&self) -> Charset {
        self.charset
    }
}

/// `detect`: the detector's best result's decode-as charset, else a
/// charset the metadata names, else ISO-8859-1.
fn detect(
    tis: &mut TikaInputStream,
    metadata: &mut Metadata,
    detector: &dyn EncodingDetector,
) -> Result<Charset, TikaError> {
    let results = detector.detect(Some(tis), metadata, &mut ParseContext::new())?;
    if let Some(result) = results.first() {
        let decode_as = result.get_decode_as();
        if decode_as != result.get_charset() {
            metadata.set(&tika_core_properties::DECODED_CHARSET, decode_as.name());
        }
        return Ok(decode_as);
    }
    // TIKA-4683: the charset parameter of Content-Type, or a bare label in
    // Content-Encoding
    let meta_charset = MetadataCharsetDetector::charset_from_content_type(metadata)
        .or_else(|| MetadataCharsetDetector::charset_from_content_encoding(metadata));
    if let Some(cs) = meta_charset {
        metadata.set(&tika_core_properties::DETECTED_ENCODING, cs.name());
        metadata.set(
            &tika_core_properties::ENCODING_DETECTOR,
            "AutoDetectReader-charset-metadata-fallback",
        );
        return Ok(cs);
    }
    // TIKA-4683: ISO-8859-1 rather than an exception
    let fallback = Charset::for_name("ISO-8859-1").expect("a JDK charset");
    metadata.set(&tika_core_properties::DETECTED_ENCODING, fallback.name());
    metadata.set(
        &tika_core_properties::ENCODING_DETECTOR,
        "AutoDetectReader-default-fallback",
    );
    Ok(fallback)
}

impl Reader for AutoDetectReader<'_> {
    fn read_chars(&mut self, out: &mut String, max: usize) -> io::Result<usize> {
        self.reader.read_chars(out, max)
    }
}
