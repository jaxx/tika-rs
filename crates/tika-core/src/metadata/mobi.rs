// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.Mobi`.
//!
//! Keys of Mobipocket and Kindle books (.mobi, .prc, .azw, .azw3), from the
//! MOBI header and the EXTH records of record 0. The Dublin Core keys carry
//! what EXTH has a standard name for.

use super::Property;

pub const MOBI_PREFIX: &str = "mobi:";

properties! {
    /// The MOBI header's file version: 6 and below is the classic format, 8
    /// and above KF8.
    VERSION = Property::external_integer("mobi:version");
    /// How the text records are compressed.
    COMPRESSION = Property::external_closed_choice("mobi:compression", &["huffcdic", "none", "palmdoc", "unknown"]);
    /// Whether the text is encrypted (Mobipocket DRM), and with which scheme.
    ENCRYPTION = Property::external_closed_choice("mobi:encryption", &["mobipocket", "none", "old-mobipocket", "unknown"]);
    /// The Kindle content type from EXTH 501, `EBOK` for a book, `PDOC` for a
    /// personal document, `MAGZ` for a magazine and so on.
    CDE_TYPE = Property::external_text("mobi:cde-type");
    /// Whether the file is a hybrid, a classic book with a KF8 book behind a
    /// boundary record.
    HYBRID = Property::external_boolean("mobi:hybrid");
}
