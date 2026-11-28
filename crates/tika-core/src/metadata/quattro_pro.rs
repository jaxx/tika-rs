// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.QuattroPro`.
//!
//! QuattroPro properties collection.

use super::Property;

pub const QUATTROPRO_METADATA_NAME_PREFIX: &str = "quattropro";

properties! {
    /// ID.
    ID = Property::internal_text("quattropro:id");
    /// Version.
    VERSION = Property::internal_integer("quattropro:version");
    /// Build.
    BUILD = Property::internal_integer("quattropro:build");
    /// Lowest version.
    LOWEST_VERSION = Property::internal_integer("quattropro:lowest-version");
}
