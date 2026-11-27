// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.Office`.

use std::sync::LazyLock;

use super::{KeyPrefix, Property, dublin_core};

pub const NAMESPACE_URI_DOC_META: &str = "urn:oasis:names:tc:opendocument:xmlns:meta:1.0";
pub const PREFIX_DOC_META: &str = "meta";
pub const USER_DEFINED_METADATA_NAME_PREFIX: &str = "custom:";
pub const UNLINKED_SHEET: i32 = -1;

/// User-defined document properties (`custom:<name>`).
pub static USER_DEFINED: LazyLock<KeyPrefix> = LazyLock::new(|| {
    KeyPrefix::file(
        USER_DEFINED_METADATA_NAME_PREFIX,
        "OOXML/OLE2/ODF user-defined document properties",
    )
});

pub(crate) fn register_prefixes() {
    LazyLock::force(&USER_DEFINED);
}

properties! {
    KEYWORDS = Property::composite(
        &Property::internal_text_bag("meta:keyword"),
        std::slice::from_ref(&*dublin_core::SUBJECT),
    );
    INITIAL_AUTHOR = Property::internal_text("meta:initial-author");
    LAST_AUTHOR = Property::internal_text("meta:last-author");
    AUTHOR = Property::internal_text_bag("meta:author");
    CREATION_DATE = Property::internal_date("meta:creation-date");
    SAVE_DATE = Property::internal_date("meta:save-date");
    PRINT_DATE = Property::internal_date("meta:print-date");
    SLIDE_COUNT = Property::internal_integer("meta:slide-count");
    PAGE_COUNT = Property::internal_integer("meta:page-count");
    PARAGRAPH_COUNT = Property::internal_integer("meta:paragraph-count");
    LINE_COUNT = Property::internal_integer("meta:line-count");
    WORD_COUNT = Property::internal_integer("meta:word-count");
    CHARACTER_COUNT = Property::internal_integer("meta:character-count");
    CHARACTER_COUNT_WITH_SPACES = Property::internal_integer("meta:character-count-with-spaces");
    TABLE_COUNT = Property::internal_integer("meta:table-count");
    IMAGE_COUNT = Property::internal_integer("meta:image-count");
    OBJECT_COUNT = Property::internal_integer("meta:object-count");
    PROG_ID = Property::internal_text("msoffice:prog-id");
    OCX_NAME = Property::internal_text("msoffice:ocx-name");
    EMBEDDED_STORAGE_CLASS_ID = Property::internal_text("msoffice:embedded-storage-class-id");
    HAS_HIDDEN_SHEETS = Property::internal_boolean("msoffice:excel:has-hidden-sheets");
    HAS_HIDDEN_COLUMNS = Property::internal_boolean("msoffice:excel:has-hidden-cols");
    HAS_HIDDEN_ROWS = Property::internal_boolean("msoffice:excel:has-hidden-rows");
    HAS_VERY_HIDDEN_SHEETS = Property::internal_boolean("msoffice:excel:has-very-hidden-sheets");
    HIDDEN_SHEET_NAMES = Property::internal_text_bag("msoffice:excel:hidden-sheet-names");
    VERY_HIDDEN_SHEET_NAMES = Property::internal_text_bag("msoffice:excel:very-hidden-sheet-names");
    PROTECTED_WORKSHEET = Property::internal_boolean("msoffice:excel:protected-worksheet");
    WORKBOOK_CODENAME = Property::internal_text("msoffice:excel:workbook-codename");
    HAS_DATA_CONNECTIONS = Property::internal_boolean("msoffice:excel:has-data-connections");
    HAS_EXTERNAL_LINKS = Property::internal_boolean("msoffice:excel:has-external-links");
    HAS_WEB_QUERIES = Property::internal_boolean("msoffice:excel:has-web-queries");
    HAS_EXTERNAL_OLE_OBJECTS = Property::internal_boolean("msoffice:has-external-ole-objects");
    HAS_FIELD_HYPERLINKS = Property::internal_boolean("msoffice:has-field-hyperlinks");
    HAS_HOVER_HYPERLINKS = Property::internal_boolean("msoffice:has-hover-hyperlinks");
    HAS_VML_HYPERLINKS = Property::internal_boolean("msoffice:has-vml-hyperlinks");
    HAS_COMMENTS = Property::internal_boolean("msoffice:has-comments");
    COMMENT_PERSONS = Property::internal_text_bag("msoffice:comment-person-display-name");
    HAS_HIDDEN_SLIDES = Property::internal_boolean("msoffice:ppt:has-hidden-slides");
    NUM_HIDDEN_SLIDES = Property::internal_integer("msoffice:ppt:num-hidden-slides");
    HAS_ANIMATIONS = Property::internal_boolean("msoffice:ppt:has-animations");
    NUM_UNLISTED_SLIDES = Property::internal_integer("msoffice:ppt:num-unlisted-slides");
    UNLISTED_SLIDE_NAMES = Property::internal_text_bag("msoffice:ppt:unlisted-slide-names");
    HAS_HIDDEN_TEXT = Property::internal_boolean("msoffice:doc:has-hidden-text");
    HAS_TRACK_CHANGES = Property::internal_boolean("msoffice:has-track-changes");
    HAS_DDE_LINKS = Property::internal_boolean("msoffice:excel:has-dde-links");
    HAS_MAIL_MERGE = Property::internal_boolean("msoffice:doc:has-mail-merge");
    HAS_ATTACHED_TEMPLATE = Property::internal_boolean("msoffice:doc:has-attached-template");
    HAS_SUBDOCUMENTS = Property::internal_boolean("msoffice:doc:has-subdocuments");
    HAS_EXTERNAL_PIVOT_DATA = Property::internal_boolean("msoffice:excel:has-external-pivot-data");
    HAS_POWER_QUERY = Property::internal_boolean("msoffice:excel:has-power-query");
    HAS_LINKED_OLE_OBJECTS = Property::internal_boolean("msoffice:has-linked-ole-objects");
    HAS_EXTERNAL_CHART_DATA = Property::internal_boolean("msoffice:has-external-chart-data");
    HAS_FRAMESETS = Property::internal_boolean("msoffice:doc:has-framesets");
    HAS_UNREFERENCED_PARTS = Property::internal_boolean("msoffice:has-unreferenced-parts");
    UNREFERENCED_PART_NAMES = Property::internal_text_bag("msoffice:unreferenced-part-names");
    SHEET_NUMBER = Property::internal_integer("msoffice:excel:sheet-number");
    SHEET_NUMBERS = Property::internal_integer_sequence("msoffice:excel:sheet-numbers");
}
