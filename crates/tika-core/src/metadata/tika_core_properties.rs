// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.TikaCoreProperties`: Tika's own
//! (`tk:`) keys plus aliases of common keys from other namespaces.

use std::fmt;

use super::Property;
use crate::java::{java_is_blank, java_is_whitespace};

pub use super::dublin_core::{
    CONTRIBUTOR, COVERAGE, CREATED, CREATOR, DESCRIPTION, FORMAT, IDENTIFIER, LANGUAGE, MODIFIED,
    PUBLISHER, RELATION, RIGHTS, SOURCE, SUBJECT, TITLE, TYPE,
};
pub use super::geographic::{ALTITUDE, LATITUDE, LONGITUDE};
pub use super::office::{LAST_AUTHOR as MODIFIER, PRINT_DATE};
pub use super::office_open_xml_extended::COMMENTS;
pub use super::xmp::{CREATOR_TOOL, METADATA_DATE, RATING};

pub const NAMESPACE_PREFIX_DELIMITER: &str = ":";
pub const TIKA_META_PREFIX: &str = "tk:";
pub const LEGACY_TIKA_META_PREFIX: &str = "X-TIKA:";
pub const TIKA_META_EXCEPTION_PREFIX: &str = "tk:exception:";
pub const TIKA_META_WARN_PREFIX: &str = "tk:warn:";
pub const EMBEDDED_RESOURCE_TYPE_KEY: &str = "tk:embedded-resource-type";

/// `tk:digest:<suffix>`, registered. Panics on a blank suffix or one
/// containing whitespace.
pub fn digest_property(suffix: &str) -> Property {
    if java_is_blank(suffix) {
        panic!("digest suffix must not be blank");
    }
    if suffix.chars().any(java_is_whitespace) {
        panic!("digest suffix must not contain whitespace: '{suffix}'");
    }
    Property::reserved_internal_text(&format!("tk:digest:{suffix}"))
}

/// Java `TikaCoreProperties.EmbeddedResourceType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EmbeddedResourceType {
    /// Image intended to be displayed in a rendering of the file.
    Inline,
    /// Standard attachment, as in email.
    Attachment,
    /// Code intended to be run by the application.
    Macro,
    /// E.g. XMP, XFA.
    Metadata,
    /// Embedded font file.
    Font,
    Thumbnail,
    /// The file has been rendered.
    Rendering,
    /// An earlier version of the file.
    Version,
    /// OOXML inline alternate format chunk.
    AlternateFormatChunk,
}

impl fmt::Display for EmbeddedResourceType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Inline => "INLINE",
            Self::Attachment => "ATTACHMENT",
            Self::Macro => "MACRO",
            Self::Metadata => "METADATA",
            Self::Font => "FONT",
            Self::Thumbnail => "THUMBNAIL",
            Self::Rendering => "RENDERING",
            Self::Version => "VERSION",
            Self::AlternateFormatChunk => "ALTERNATE_FORMAT_CHUNK",
        })
    }
}

impl EmbeddedResourceType {
    /// `values()`.
    pub const ALL: [EmbeddedResourceType; 9] = [
        Self::Inline,
        Self::Attachment,
        Self::Macro,
        Self::Metadata,
        Self::Font,
        Self::Thumbnail,
        Self::Rendering,
        Self::Version,
        Self::AlternateFormatChunk,
    ];

    /// `valueOf(name)`: the constant with exactly this name.
    pub fn value_of(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.to_string() == name)
    }
}

properties! {
    EMBEDDED_DEPTH = Property::reserved_internal_integer("tk:embedded-depth");
    EMBEDDED_RESOURCE_PATH = Property::reserved_internal_text("tk:embedded-resource-path");
    FINAL_EMBEDDED_RESOURCE_PATH =
        Property::reserved_internal_text("tk:final-embedded-resource-path");
    EMBEDDED_ID_PATH = Property::reserved_internal_text("tk:embedded-id-path");
    EMBEDDED_ID = Property::reserved_internal_integer("tk:embedded-id");
    PARSE_TIME_MILLIS = Property::reserved_internal_text("tk:parse-time-millis");
    TIKA_CONTENT_HANDLER_TYPE = Property::reserved_internal_text("tk:content-handler-type");
    TIKA_CONTENT = Property::reserved_internal_text("tk:content");
    TIKA_CHUNKS = Property::reserved_internal_json("tk:chunks");
    OCR_WARNINGS = Property::reserved_internal_text_bag("tk:ocr-warnings");
    INFERENCE_RELEASED = Property::reserved_internal_text_bag("tk:inference-released");
    CONTAINER_EXCEPTION = Property::reserved_internal_text("tk:exception:container-exception");
    EMBEDDED_EXCEPTION = Property::reserved_internal_text_bag("tk:exception:embedded-exception");
    EMBEDDED_BYTES_EXCEPTION =
        Property::reserved_internal_text_bag("tk:exception:embedded-bytes-exception");
    EMBEDDED_WARNING = Property::reserved_internal_text_bag("tk:exception:embedded-warning");
    EMBEDDED_PARSER = Property::reserved_internal_text("tk:exception:embedded-parser");
    WRITE_LIMIT_REACHED = Property::reserved_internal_boolean("tk:exception:write-limit-reached");
    EMBEDDED_RESOURCE_LIMIT_REACHED =
        Property::reserved_internal_boolean("tk:exception:embedded-resource-limit-reached");
    EMBEDDED_DEPTH_LIMIT_REACHED =
        Property::reserved_internal_boolean("tk:exception:embedded-depth-limit-reached");
    XML_EXTERNAL_REFERENCE = Property::reserved_internal_text_bag("tk:xml-external-reference");
    XML_EXTERNAL_REFERENCE_COUNT =
        Property::reserved_internal_integer("tk:xml-external-reference-count");
    XML_EXTERNAL_REFERENCE_EMBEDDED =
        Property::reserved_internal_boolean("tk:xml-external-reference-embedded");
    TASK_DEADLINE_REACHED =
        Property::reserved_internal_boolean("tk:exception:task-deadline-reached");
    TIKA_META_EXCEPTION_WARNING = Property::reserved_internal_text_bag("tk:exception:warn");
    TRUNCATED_METADATA = Property::reserved_internal_boolean("tk:warn:truncated-metadata");
    TRUNCATED_CONTENT_FOR_DETECTION =
        Property::reserved_internal_boolean("tk:truncated-content-for-detection");
    DETECTION_CONTENT_LENGTH = Property::reserved_internal_integer("tk:detection-content-length");
    TIKA_META_EXCEPTION_EMBEDDED_STREAM =
        Property::reserved_internal_text_bag("tk:exception:embedded-stream-exception");
    TIKA_PARSED_BY = Property::reserved_internal_text_bag("tk:parsed-by");
    TIKA_PARSED_BY_FULL_SET = Property::reserved_internal_text_bag("tk:parsed-by-full-set");
    TIKA_DETECTED_LANGUAGE = Property::reserved_external_text_bag("tk:detected-language");
    TIKA_DETECTED_LANGUAGE_CONFIDENCE =
        Property::reserved_external_text_bag("tk:detected-language-confidence");
    TIKA_DETECTED_LANGUAGE_CONFIDENCE_RAW =
        Property::reserved_external_real_seq("tk:detected-language-confidence-raw");
    RESOURCE_NAME_KEY = Property::reserved_internal_text("tk:resource-name");
    RESOURCE_NAME_EXTENSION_INFERRED =
        Property::reserved_external_boolean("tk:resource-name-extension-inferred");
    EMBEDDED_RELATIONSHIP_ID = Property::reserved_internal_text("tk:embedded-relationship-id");
    ORIGINAL_RESOURCE_NAME = Property::reserved_internal_text_bag("tk:orig-resource-name");
    SOURCE_PATH = Property::reserved_internal_text("tk:source-path");
    INTERNAL_PATH = Property::reserved_internal_text("tk:internal-path");
    CONTENT_TYPE_HINT = Property::reserved_internal_text("tk:content-type-hint");
    CONTENT_TYPE_USER_OVERRIDE = Property::reserved_internal_text("tk:content-type-override");
    CONTENT_TYPE_PARSER_OVERRIDE =
        Property::reserved_internal_text("tk:content-type-parser-override");
    CONTENT_TYPE_MAGIC_DETECTED =
        Property::reserved_internal_text("tk:content-type-magic-detected");
    NUM_IMAGES = Property::reserved_internal_integer("tk:num-images");
    // Java's choice list omits FONT, VERSION and ALTERNATE_FORMAT_CHUNK; kept as-is.
    EMBEDDED_RESOURCE_TYPE = Property::reserved_internal_closed_choice(
        EMBEDDED_RESOURCE_TYPE_KEY,
        &["ATTACHMENT", "INLINE", "METADATA", "MACRO", "THUMBNAIL", "RENDERING"],
    );
    HAS_SIGNATURE = Property::reserved_internal_boolean("tk:has-signature");
    SIGNATURE_NAME = Property::reserved_internal_text_bag("tk:signature:name");
    SIGNATURE_DATE = Property::reserved_internal_date_bag("tk:signature:date");
    SIGNATURE_LOCATION = Property::reserved_internal_text_bag("tk:signature:location");
    SIGNATURE_REASON = Property::reserved_internal_text_bag("tk:signature:reason");
    SIGNATURE_FILTER = Property::reserved_internal_text_bag("tk:signature:filter");
    SIGNATURE_CONTACT_INFO = Property::reserved_internal_text_bag("tk:signature:contact-info");
    IS_ENCRYPTED = Property::reserved_internal_boolean("tk:encrypted");
    DETECTED_ENCODING = Property::reserved_external_text("tk:detected-encoding");
    ENCODING_DETECTOR = Property::reserved_external_text("tk:encoding-detector");
    ENCODING_DETECTION_TRACE = Property::reserved_external_text("tk:encoding-detection-trace");
    DECODED_CHARSET = Property::reserved_external_text("tk:decoded-charset");
    VERSION_COUNT = Property::reserved_external_integer("tk:version-count");
    VERSION_NUMBER = Property::reserved_external_integer("tk:version-number");
    PIPES_RESULT = Property::reserved_external_text("tk:pipes-result");
}
