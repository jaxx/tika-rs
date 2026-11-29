// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.MetadataCharsetDetector`.

use std::io;

use crate::detect::encoding_detector::{EncodingDetector, EncodingResult, ResultType};
use crate::io::TikaInputStream;
use crate::java::nio::charset::Charset;
use crate::metadata::{Metadata, http_headers, tika_core_properties};
use crate::mime::MediaType;
use crate::parser::ParseContext;

/// `MetadataCharsetDetector`: a charset the metadata declares, read
/// without touching the stream. Looks at the `charset` parameter of
/// `Content-Type`, then of `tk:content-type-hint`, then at a bare label in
/// `Content-Encoding`; gives one declarative result.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MetadataCharsetDetector;

impl MetadataCharsetDetector {
    /// `charsetFromContentType(metadata)`.
    pub fn charset_from_content_type(metadata: &Metadata) -> Option<Charset> {
        charset_from_media_type(metadata.get(&http_headers::CONTENT_TYPE))
    }

    /// `charsetFromContentTypeHint(metadata)`.
    pub fn charset_from_content_type_hint(metadata: &Metadata) -> Option<Charset> {
        charset_from_media_type(metadata.get(&tika_core_properties::CONTENT_TYPE_HINT))
    }

    /// `charsetFromContentEncoding(metadata)`.
    pub fn charset_from_content_encoding(metadata: &Metadata) -> Option<Charset> {
        parse_charset(metadata.get(&http_headers::CONTENT_ENCODING))
    }
}

fn charset_from_media_type(content_type: Option<&str>) -> Option<Charset> {
    let media_type = MediaType::parse(content_type?)?;
    parse_charset(media_type.parameters().get("charset").map(String::as_str))
}

fn parse_charset(label: Option<&str>) -> Option<Charset> {
    let label = label?;
    if crate::java::java_is_blank(label) {
        return None;
    }
    // Charset.forName(label.trim()); an illegal or unknown name is null
    let cs = Charset::for_name(crate::java::java_trim(label)).ok()?;
    Some(normalize_whatwg(cs))
}

/// `normalizeWhatwg`: ISO-8859-1 and US-ASCII labels mean windows-1252.
fn normalize_whatwg(cs: Charset) -> Charset {
    match cs.name() {
        "ISO-8859-1" | "US-ASCII" => Charset::for_name("windows-1252").unwrap_or(cs),
        _ => cs,
    }
}

impl EncodingDetector for MetadataCharsetDetector {
    fn detect(
        &self,
        _tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> io::Result<Vec<EncodingResult>> {
        let cs = Self::charset_from_content_type(metadata)
            .or_else(|| Self::charset_from_content_type_hint(metadata))
            .or_else(|| Self::charset_from_content_encoding(metadata));
        Ok(match cs {
            Some(cs) => vec![EncodingResult::with_type(
                cs,
                1.0,
                Some(cs.name()),
                ResultType::Declarative,
            )],
            None => Vec::new(),
        })
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.detect.MetadataCharsetDetector"
    }
}
