// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.XMPPDF`.
//!
//! Metadata keys for the XMP PDF Schema

use super::Property;

pub const PREFIX: &str = "xmp:pdf:";

properties! {
    /// Unordered text strings of about.
    ABOUT = Property::external_text_bag("xmp:pdf:About");
    /// Unordered text strings of keywords.
    KEY_WORDS = Property::external_text_bag("xmp:pdf:Keywords");
    PDF_VERSION = Property::external_text("xmp:pdf:PDFVersion");
    PRODUCER = Property::external_text("xmp:pdf:Producer");
    TRAPPED = Property::external_text("xmp:pdf:Trapped");
}
