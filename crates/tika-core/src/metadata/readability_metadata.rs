// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.ReadabilityMetadata`.
//!
//! Keys written by `org.apache.tika.parser.html.ReadabilityJsoupFilter`.
//! Values are Readability's own strings; `PUBLISHED_TIME` is not parsed.

use super::Property;

pub const PREFIX: &str = "tk:readability:";
pub const STATUS_EXTRACTED: &str = "extracted";
/// `isProbablyReaderable` said no and it is required; the whole document was
/// emitted.
pub const STATUS_NOT_READERABLE: &str = "not-readerable";
/// Nothing article-like was found; the whole document was emitted.
pub const STATUS_NO_ARTICLE: &str = "no-article";
/// A size or work limit was exceeded; the whole document was emitted.
pub const STATUS_LIMIT: &str = "limit-exceeded";
/// Readability failed; the whole document was emitted.
pub const STATUS_ERROR: &str = "error";

properties! {
    STATUS = Property::reserved_internal_closed_choice("tk:readability:status", &["error", "extracted", "limit-exceeded", "no-article", "not-readerable"]);
    /// Result of Readability's `isProbablyReaderable` pre-check, recorded
    /// whether or not it is required.
    READERABLE = Property::reserved_internal_boolean("tk:readability:readerable");
    TITLE = Property::reserved_internal_text("tk:readability:title");
    BYLINE = Property::reserved_internal_text("tk:readability:byline");
    EXCERPT = Property::reserved_internal_text("tk:readability:excerpt");
    SITE_NAME = Property::reserved_internal_text("tk:readability:site-name");
    PUBLISHED_TIME = Property::reserved_internal_text("tk:readability:published-time");
    LANG = Property::reserved_internal_text("tk:readability:lang");
    DIR = Property::reserved_internal_text("tk:readability:dir");
}
