// SPDX-License-Identifier: Apache-2.0

//! Port of Java's tika-encoding-detector-html: the charset an HTML
//! document declares in a `<meta>` tag.
//!
//! - [`HtmlEncodingDetector`], the one in Java's service file (and so in
//!   the default chain): a regex over the first 8 KiB read as ASCII.
//! - [`charsetdetector::StandardHtmlEncodingDetector`]: the WHATWG
//!   prescan algorithm, not registered (Java `spi = false`).

pub mod charsetdetector;
mod html_encoding_detector;
mod tika_html_charset_aliases;

pub use html_encoding_detector::{HtmlEncodingDetector, HtmlEncodingDetectorConfig};

use tika_core::detect::EncodingDetector;

/// The encoding detectors this module's service file lists
/// (`META-INF/services/org.apache.tika.detect.EncodingDetector`).
pub fn encoding_detectors() -> Vec<std::sync::Arc<dyn EncodingDetector>> {
    vec![std::sync::Arc::new(HtmlEncodingDetector::new())]
}

/// Reads until `buf` is full or the stream ends (Java's read loop).
fn read_fully(input: &mut dyn std::io::Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match input.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(m) => n += m,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

/// `Charset.forName` of the first name the JDK has (the alias tables'
/// `charset(String...)`).
fn first_charset(names: &[&str]) -> Option<tika_core::java::nio::charset::Charset> {
    names
        .iter()
        .find_map(|n| tika_core::java::nio::charset::Charset::for_name(n).ok())
}
