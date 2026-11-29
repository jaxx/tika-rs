// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.html.charsetdetector`: the WHATWG
//! "prescan a byte stream to determine its encoding" algorithm.

mod charset_aliases;
mod charset_detection_result;
pub mod charsets;
mod meta_processor;
mod pre_scanner;
mod standard_html_encoding_detector;

pub use standard_html_encoding_detector::StandardHtmlEncodingDetector;
