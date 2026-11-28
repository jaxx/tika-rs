// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.RTFMetadata`.

use std::sync::LazyLock;

use super::{KeyPrefix, Property};

pub const PREFIX_RTF_META: &str = "rtf";
pub const RTF_PICT_META_PREFIX: &str = "rtf:pict:";

/// Open (file-controlled) RTF embedded-object property names built off
/// `RTF_PICT_META_PREFIX`.
pub static PICT: LazyLock<KeyPrefix> = LazyLock::new(|| {
    KeyPrefix::file(
        "rtf:pict:",
        "RTF embedded picture-object property pairs (sn/sv); file-controlled names",
    )
});

pub(crate) fn register_prefixes() {
    LazyLock::force(&PICT);
}

properties! {
    /// if set to true, this means that an image file is probably a "thumbnail"
    /// any time a pict/emf/wmf is in an object
    THUMBNAIL = Property::internal_boolean("rtf:thumbnail");
    /// if an application and version is given as part of the embedded object,
    /// this is the literal string
    EMBEDDED_APP_VERSION = Property::internal_text("rtf:embedded-app-version");
    EMBEDDED_CLASS = Property::internal_text("rtf:embedded-class");
    EMBEDDED_TOPIC = Property::internal_text("rtf:embedded-topic");
    EMBEDDED_ITEM = Property::internal_text("rtf:embedded-item");
    CONTAINS_ENCAPSULATED_HTML = Property::internal_boolean("rtf:contains-encapsulated-html");
}
