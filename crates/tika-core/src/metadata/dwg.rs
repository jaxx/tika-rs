// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.DWG`.
//!
//! DWG-specific properties surfaced by LibreDWG's dwgread JSON output.

use std::sync::LazyLock;

use super::{KeyPrefix, Property};

pub const DWG_PREFIX: &str = "dwg:";

pub static RAW_FIELD: LazyLock<KeyPrefix> =
    LazyLock::new(|| KeyPrefix::file("dwg:", "DWGRead JSON header/summary field names"));

pub(crate) fn register_prefixes() {
    LazyLock::force(&RAW_FIELD);
}

properties! {
    APPLICATION_NAME = Property::external_text("dwg:application-name");
    APPLICATION_VERSION = Property::external_text("dwg:application-version");
    APPLICATION_COMMENT = Property::external_text("dwg:application-comment");
    PRODUCT_INFO = Property::external_text("dwg:product-info");
}
