// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.OfficeOpenXMLCore`.
//!
//! Core properties as defined in the Office Open XML specification part Two
//! that are not in the DublinCore namespace. There is also a keyword property
//! definition in the specification which is omitted here, because Tika should
//! stick to the DublinCore/IPTC definition.

use super::Property;

pub const NAMESPACE_URI: &str =
    "http://schemas.openxmlformats.org/package/2006/metadata/core-properties/";
pub const PREFIX: &str = "cp";

properties! {
    /// A categorization of the content of this package.
    CATEGORY = Property::external_text("cp:category");
    /// The status of the content.
    CONTENT_STATUS = Property::external_text("cp:contentStatus");
    /// The user who performed the last modification. The identification is
    /// environment-specific.
    LAST_MODIFIED_BY = Property::external_text("cp:lastModifiedBy");
    /// The date and time of the last printing.
    LAST_PRINTED = Property::external_date("cp:lastPrinted");
    /// The revision number.
    REVISION = Property::external_text("cp:revision");
    /// The version number. This value is set by the user or by the
    /// application.
    VERSION = Property::external_text("cp:version");
}
