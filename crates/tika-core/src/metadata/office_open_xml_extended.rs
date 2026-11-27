// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.OfficeOpenXMLExtended`.

use super::Property;

pub const NAMESPACE_URI: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/extended-properties/";
pub const WORD_PROCESSING_NAMESPACE_URI: &str =
    "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
pub const PREFIX: &str = "extended-properties";
pub const WORD_PROCESSING_PREFIX: &str = "w";
pub const SECURITY_NONE: &str = "None";
pub const SECURITY_PASSWORD_PROTECTED: &str = "PasswordProtected";
pub const SECURITY_READ_ONLY_RECOMMENDED: &str = "ReadOnlyRecommended";
pub const SECURITY_READ_ONLY_ENFORCED: &str = "ReadOnlyEnforced";
pub const SECURITY_LOCKED_FOR_ANNOTATIONS: &str = "LockedForAnnotations";
pub const SECURITY_UNKNOWN: &str = "Unknown";

properties! {
    TEMPLATE = Property::external_text("extended-properties:Template");
    MANAGER = Property::external_text_bag("extended-properties:Manager");
    COMPANY = Property::external_text("extended-properties:Company");
    PRESENTATION_FORMAT = Property::external_text("extended-properties:PresentationFormat");
    NOTES = Property::external_integer("extended-properties:Notes");
    TOTAL_TIME = Property::external_integer("extended-properties:TotalTime");
    HIDDEN_SLIDES = Property::external_integer("extended-properties:HiddenSlides");
    APPLICATION = Property::external_text("extended-properties:Application");
    APP_VERSION = Property::external_text("extended-properties:AppVersion");
    DOC_SECURITY = Property::external_integer("extended-properties:DocSecurity");
    DOC_SECURITY_STRING = Property::external_closed_choice(
        "extended-properties:doc-security-string",
        &[
            SECURITY_NONE,
            SECURITY_PASSWORD_PROTECTED,
            SECURITY_READ_ONLY_RECOMMENDED,
            SECURITY_READ_ONLY_ENFORCED,
            SECURITY_LOCKED_FOR_ANNOTATIONS,
            SECURITY_UNKNOWN,
        ],
    );
    COMMENTS = Property::external_text_bag("w:Comments");
}
