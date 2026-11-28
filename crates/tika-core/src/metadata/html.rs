// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.HTML`.

use std::sync::LazyLock;

use super::{KeyPrefix, Property};

pub const PREFIX_HTML_META: &str = "html:";

pub static SCRAPED_META: LazyLock<KeyPrefix> = LazyLock::new(|| {
    KeyPrefix::file(
        "html:",
        "scraped <meta>/http-equiv/OpenGraph names not mapped to a Property",
    )
});

pub(crate) fn register_prefixes() {
    LazyLock::force(&SCRAPED_META);
}

properties! {
    /// If a script element contains a src value, this value is set in the
    /// embedded document's metadata
    SCRIPT_SOURCE = Property::internal_text("html:scriptSrc");
}
