// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.WordPerfect`.
//!
//! WordPerfect properties collection.

use super::Property;

pub const WORDPERFECT_METADATA_NAME_PREFIX: &str = "wordperfect";

properties! {
    /// File size as defined in document header.
    FILE_SIZE = Property::internal_text("wordperfect:file-size");
    /// File identifier.
    FILE_ID = Property::internal_text("wordperfect:file-id");
    /// Product type.
    PRODUCT_TYPE = Property::internal_integer("wordperfect:product-type");
    /// File type.
    FILE_TYPE = Property::internal_integer("wordperfect:file-type");
    /// Major version.
    MAJOR_VERSION = Property::internal_integer("wordperfect:major-version");
    /// Minor version.
    MINOR_VERSION = Property::internal_integer("wordperfect:minor-version");
    /// Is encrypted?.
    ENCRYPTED = Property::internal_boolean("wordperfect:encrypted");
}
