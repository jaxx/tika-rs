// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.Epub`.
//!
//! EPub properties collection.

use super::Property;

pub const EPUB_PREFIX: &str = "epub:";

properties! {
    /// This is set to &quot;pre-paginated&quot; if any itemref on the spine or
    /// the metadata has a &quot;pre-paginated&quot; value,
    /// &quot;reflowable&quot; otherwise.
    RENDITION_LAYOUT = Property::external_closed_choice("epub:rendition:layout", &["pre-paginated", "reflowable"]);
    VERSION = Property::external_text("epub:version");
}
