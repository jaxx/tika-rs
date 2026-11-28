// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.Font`.

use super::Property;

pub const PREFIX_FONT_META: &str = "font";

properties! {
    /// Basic name of a font used in a file
    FONT_NAME = Property::internal_text_bag("font:name");
}
