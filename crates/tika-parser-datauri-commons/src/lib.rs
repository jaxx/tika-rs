// SPDX-License-Identifier: Apache-2.0

//! Port of Java Tika's `tika-parser-datauri-commons`: RFC 2397 `data:`
//! URIs (`DataURIScheme`, `DataURISchemeUtil`), which parsers extract as
//! embedded documents.

use std::sync::LazyLock;

use regex::Regex;
use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::java::nio::charset::{Charset, CharsetError};
use tika_core::mime::MediaType;

/// `DataURIScheme`: one parsed `data:` URI.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DataURIScheme {
    raw_media_type_string: Option<String>,
    is_base64: bool,
    data: Vec<u8>,
}

impl DataURIScheme {
    /// `getInputStream()`.
    pub fn get_input_stream(&self) -> TikaInputStream {
        TikaInputStream::from_bytes(self.data.clone())
    }

    /// The decoded bytes.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// `getMediaType()`: the type before `,` (or `;base64,`), `None` when
    /// it is empty or does not parse.
    pub fn get_media_type(&self) -> Option<MediaType> {
        self.raw_media_type_string
            .as_deref()
            .and_then(MediaType::parse)
    }

    /// `isBase64()`.
    pub fn is_base64(&self) -> bool {
        self.is_base64
    }
}

/// `DataURISchemeParseException`: a `TikaException`.
pub fn data_uri_scheme_parse_exception(message: &str) -> TikaError {
    TikaError::tika(message)
}

/// `DataURISchemeUtil.UNSPECIFIED_MEDIA_TYPE`.
pub const UNSPECIFIED_MEDIA_TYPE: &str = "text/plain;charset=US-ASCII";

static PARSE_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)data:([^,]*?)(base64)?,(.*)$").expect("a regex"));
static EXTRACT_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?s)data:([^,]*?)(base64)?,([^"']*)["']"#).expect("a regex"));

/// `DataURISchemeUtil`.
#[derive(Debug, Clone, Copy, Default)]
pub struct DataURISchemeUtil;

impl DataURISchemeUtil {
    pub fn new() -> Self {
        DataURISchemeUtil
    }

    /// `parse(string)`: the first `data:` URI in `string`, running to its
    /// end. A `DataURISchemeParseException` (a `TikaException`) when there
    /// is none; Java's unchecked exceptions from [`build`] come back as
    /// runtime errors.
    pub fn parse(&self, string: &str) -> Result<DataURIScheme, TikaError> {
        match PARSE_PATTERN.captures(string) {
            Some(c) => build(
                c.get(1).map(|m| m.as_str()),
                c.get(2).is_some(),
                c.get(3).map(|m| m.as_str()),
            ),
            None => Err(data_uri_scheme_parse_exception(
                "Couldn't find expected pattern",
            )),
        }
    }

    /// `extract(string)`: every quoted `data:` URI in `string` (one that
    /// ends at a `"` or `'`).
    pub fn extract(&self, string: &str) -> Result<Vec<DataURIScheme>, TikaError> {
        EXTRACT_PATTERN
            .captures_iter(string)
            .map(|c| {
                build(
                    c.get(1).map(|m| m.as_str()),
                    c.get(2).is_some(),
                    c.get(3).map(|m| m.as_str()),
                )
            })
            .collect()
    }
}

fn runtime(class_name: &'static str, message: String) -> TikaError {
    TikaError::Runtime {
        class_name,
        message,
    }
}

/// `build(mediaTypeString, isBase64, dataString)`.
fn build(
    media_type_string: Option<&str>,
    is_base64: bool,
    data_string: Option<&str>,
) -> Result<DataURIScheme, TikaError> {
    // strip out backslashes, as you might have in css
    let data_string = data_string.map(|s| s.replace('\\', " "));
    let data = match data_string.as_deref() {
        None | Some("") => Vec::new(),
        Some(s) if is_base64 => base64_decode(s),
        Some(s) => {
            // Java: MediaType.parse(...).hasParameters() on a null type
            let media_type = media_type_string
                .and_then(MediaType::parse)
                .ok_or_else(|| runtime("java.lang.NullPointerException", String::new()))?;
            let mut charset = Charset::for_name("UTF-8").expect("a JDK charset");
            if let Some(name) = media_type.parameters().get("charset") {
                match Charset::is_supported(name) {
                    Ok(true) => {
                        if let Ok(c) = Charset::for_name(name) {
                            charset = c;
                        }
                    }
                    Ok(false) => {}
                    // Charset.isSupported throws, outside Java's try
                    Err(CharsetError::IllegalCharsetName(n)) => {
                        return Err(runtime("java.nio.charset.IllegalCharsetNameException", n));
                    }
                    Err(_) => {}
                }
            }
            // a charset with no ported encoder is encoded as UTF-8
            charset.encode(s).unwrap_or_else(|| s.as_bytes().to_vec())
        }
    };
    Ok(DataURIScheme {
        raw_media_type_string: media_type_string.map(str::to_string),
        is_base64,
        data,
    })
}

/// commons-codec `Base64.decode(String)`, lenient: characters outside the
/// (standard and URL-safe) alphabet are skipped, `=` ends the data, and a
/// final partial group yields what whole bytes it holds.
pub fn base64_decode(s: &str) -> Vec<u8> {
    let value = |b: u8| -> Option<u32> {
        Some(match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32)
    };
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut work: u32 = 0;
    let mut modulus = 0;
    for b in s.bytes() {
        if b == b'=' {
            break;
        }
        if let Some(v) = value(b) {
            work = (work << 6) | v;
            modulus = (modulus + 1) % 4;
            if modulus == 0 {
                out.extend_from_slice(&[(work >> 16) as u8, (work >> 8) as u8, work as u8]);
            }
        }
    }
    match modulus {
        2 => out.push((work >> 4) as u8),
        3 => {
            let w = work >> 2;
            out.extend_from_slice(&[(w >> 8) as u8, w as u8]);
        }
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lenient_base64() {
        assert_eq!(b"GIF87a".to_vec(), base64_decode("R0lGODdh"));
        assert_eq!(b"GIF87a".to_vec(), base64_decode("R0lG\nOD dh"));
        assert_eq!(b"ab".to_vec(), base64_decode("YWI"));
        assert_eq!(b"ab".to_vec(), base64_decode("YWI=garbage"));
        assert_eq!(b"a".to_vec(), base64_decode("YQ"));
        assert_eq!(Vec::<u8>::new(), base64_decode("Y"));
        assert_eq!(vec![0xFB, 0xFF], base64_decode("-_8"));
    }
}
