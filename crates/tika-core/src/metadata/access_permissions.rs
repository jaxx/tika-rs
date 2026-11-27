// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.AccessPermissions`.

use super::Property;

/// `"access-permission" + NAMESPACE_PREFIX_DELIMITER`.
pub const PREFIX: &str = "access-permission:";

properties! {
    CAN_MODIFY = Property::external_text_bag(&format!("{PREFIX}can-modify"));
    EXTRACT_CONTENT = Property::external_text(&format!("{PREFIX}extract-content"));
    EXTRACT_FOR_ACCESSIBILITY =
        Property::external_text(&format!("{PREFIX}extract-for-accessibility"));
    ASSEMBLE_DOCUMENT = Property::external_text(&format!("{PREFIX}assemble-document"));
    FILL_IN_FORM = Property::external_text(&format!("{PREFIX}fill-in-form"));
    CAN_MODIFY_ANNOTATIONS = Property::external_text(&format!("{PREFIX}modify-annotations"));
    CAN_PRINT = Property::external_text(&format!("{PREFIX}can-print"));
    CAN_PRINT_FAITHFUL = Property::external_text(&format!("{PREFIX}can-print-faithful"));
}
