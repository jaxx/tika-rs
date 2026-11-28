// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.ExternalProcess`.

use super::Property;

/// `PREFIX_EXTERNAL_META`.
pub const PREFIX_EXTERNAL_META: &str = "external-process";

properties! {
    STD_OUT = Property::external_text("external-process:stdout");
    STD_ERR = Property::external_text("external-process:stderr");
    STD_OUT_IS_TRUNCATED = Property::external_boolean("external-process:stdout-truncated");
    STD_ERR_IS_TRUNCATED = Property::external_boolean("external-process:stderr-truncated");
    STD_OUT_LENGTH = Property::external_real("external-process:stdout-length");
    STD_ERR_LENGTH = Property::external_real("external-process:stderr-length");
    EXIT_VALUE = Property::external_integer("external-process:exit-value");
    IS_TIMEOUT = Property::external_boolean("external-process:timeout");
}
