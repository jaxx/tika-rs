// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.PDF`.
//!
//! PDF properties collection.

use std::sync::LazyLock;

use super::{KeyPrefix, Property, tika_core_properties};

pub const PDF_PREFIX: &str = "pdf:";
pub const PDFA_PREFIX: &str = "pdfa:";
pub const PDFAID_PREFIX: &str = "pdfaid:";
/// Prefix to be used for properties that record what was stored in the docinfo
/// section (as opposed to XMP)
pub const PDF_DOC_INFO_PREFIX: &str = "pdf:docinfo:";
pub const PDF_DOC_INFO_CUSTOM_PREFIX: &str = "pdf:docinfo:custom:";

pub static DOC_INFO_CUSTOM: LazyLock<KeyPrefix> =
    LazyLock::new(|| KeyPrefix::file("pdf:docinfo:custom:", "PDF Info-dict custom keys"));

pub(crate) fn register_prefixes() {
    LazyLock::force(&DOC_INFO_CUSTOM);
}

properties! {
    EOF_OFFSETS = Property::external_integer_sequence("pdf:eof-offsets");
    /// Trapped flag from the docinfo dictionary or the XMP `pdf:` schema; the
    /// docinfo value is also recorded under `DOC_INFO_TRAPPED`.
    TRAPPED = Property::internal_text("pdf:trapped");
    DOC_INFO_CREATED = Property::internal_date("pdf:docinfo:created");
    DOC_INFO_CREATOR = Property::internal_text("pdf:docinfo:creator");
    DOC_INFO_CREATOR_TOOL = Property::internal_text("pdf:docinfo:creator-tool");
    DOC_INFO_MODIFICATION_DATE = Property::internal_date("pdf:docinfo:modified");
    DOC_INFO_KEY_WORDS = Property::internal_text("pdf:docinfo:keywords");
    DOC_INFO_PRODUCER = Property::internal_text("pdf:docinfo:producer");
    DOC_INFO_SUBJECT = Property::internal_text("pdf:docinfo:subject");
    DOC_INFO_TITLE = Property::internal_text("pdf:docinfo:title");
    DOC_INFO_TRAPPED = Property::internal_text("pdf:docinfo:trapped");
    PDF_VERSION = Property::internal_rational("pdf:pdf-version");
    PDFA_VERSION = Property::internal_rational("pdfa:pdf-version");
    PDF_EXTENSION_VERSION = Property::internal_rational("pdf:pdf-extension-version");
    PDFAID_CONFORMANCE = Property::internal_text("pdfaid:conformance");
    PDFAID_PART = Property::internal_integer("pdfaid:part");
    PDFUAID_PART = Property::internal_integer("pdfuaid:part");
    PDFVT_VERSION = Property::internal_text("pdfvt:version");
    PDFVT_MODIFIED = Property::internal_date("pdfvt:modified");
    PDFXID_VERSION = Property::internal_text("pdfxid:version");
    PDFX_VERSION = Property::internal_text("pdfx:version");
    PDFX_CONFORMANCE = Property::internal_text("pdfx:conformance");
    ILLUSTRATOR_TYPE = Property::internal_text("pdf:illustrator:type");
    IS_ENCRYPTED = Property::internal_boolean("pdf:encrypted");
    PRODUCER = Property::internal_text("pdf:producer");
    /// This specifies where an action or destination would be found/triggered
    /// in the document: on document open, before close, etc.
    ///
    /// This is included in the embedded document (js only for now?), not the
    /// container PDF.
    ACTION_TRIGGER = Property::internal_text("pdf:action-trigger");
    /// This is a list of all action or destination triggers contained within a
    /// given PDF.
    ACTION_TRIGGERS = Property::internal_text_bag("pdf:action-triggers");
    ACTION_TYPES = Property::internal_text_bag("pdf:action-types");
    CHARACTERS_PER_PAGE = Property::internal_integer_sequence("pdf:chars-per-page");
    UNMAPPED_UNICODE_CHARS_PER_PAGE = Property::internal_integer_sequence("pdf:unmapped-unicode-chars-per-page");
    TOTAL_UNMAPPED_UNICODE_CHARS = Property::internal_integer("pdf:total-unmapped-unicode-chars");
    OVERALL_PERCENTAGE_UNMAPPED_UNICODE_CHARS = Property::internal_real("pdf:overall-percentage-unmapped-unicode-chars");
    /// Contains at least one damaged font for at least one character
    CONTAINS_DAMAGED_FONT = Property::internal_boolean("pdf:contains-damaged-font");
    /// Contains at least one font that is not embedded
    CONTAINS_NON_EMBEDDED_FONT = Property::internal_boolean("pdf:contains-non-embedded-font");
    /// Has XFA
    HAS_XFA = Property::internal_boolean("pdf:has-xfa");
    /// Has XMP, whether or not it is valid
    HAS_XMP = Property::internal_boolean("pdf:has-xmp");
    /// If xmp is extracted by, e.g. the XMLProfiler, where did it come from?
    /// The document's document catalog or a specific page...or?
    XMP_LOCATION = Property::internal_text("pdf:xmp-location");
    /// Has > 0 AcroForm fields
    HAS_ACROFORM_FIELDS = Property::internal_boolean("pdf:has-acro-form-fields");
    /// Has at least one AcroForm signature field (/FT /Sig), whether or not it
    /// has been signed. For documents that have been actually signed, see
    /// `TikaCoreProperties.HAS_SIGNATURE`.
    HAS_SIGNATURE_FIELDS = Property::internal_boolean("pdf:has-signature-fields");
    HAS_MARKED_CONTENT = Property::internal_boolean("pdf:has-marked-content");
    /// Pages whose text was written through the structure tree (tagged PDF
    /// extraction).
    MARKED_CONTENT_PAGES_TAGGED = Property::internal_integer("pdf:marked-content-pages-tagged");
    /// Pages of a tagged PDF that used the plain text stripper instead of the
    /// structure tree.
    MARKED_CONTENT_PAGES_FALLBACK = Property::internal_integer("pdf:marked-content-pages-fallback");
    /// Why a page ("<page>:<reason>") or the whole document
    /// ("document:<reason>") did not use the structure tree.
    MARKED_CONTENT_REJECTIONS = Property::internal_text_bag("pdf:marked-content-rejections");
    /// Has a collection element in the root. If true, this is likely a PDF
    /// Portfolio.
    HAS_COLLECTION = Property::internal_boolean("pdf:has-collection");
    EMBEDDED_FILE_DESCRIPTION = Property::external_text("pdf:embedded-file-description");
    /// If the file came from an annotation and there was a type
    EMBEDDED_FILE_ANNOTATION_TYPE = Property::internal_text("pdf:embedded-file-annotation-type");
    /// literal string from the PDEmbeddedFile#getSubtype(), should be what the
    /// PDF alleges is the embedded file's mime type
    EMBEDDED_FILE_SUBTYPE = Property::internal_text("pdf:embedded-file-subtype");
    /// If the PDF has an annotation of type 3D
    HAS_3D = Property::internal_boolean("pdf:has-3d");
    ANNOTATION_TYPES = Property::internal_text_bag("pdf:annotation-types");
    ANNOTATION_SUBTYPES = Property::internal_text_bag("pdf:annotation-subtypes");
    /// Number of 3D annotations a PDF contains. This makes `PDF.HAS_3D`
    /// redundant.
    NUM_3D_ANNOTATIONS = Property::internal_integer("pdf:num-3d-annotations");
    ASSOCIATED_FILE_RELATIONSHIP = Property::internal_text("pdf:associated-file-relationship");
    /// This is a zero-based number for incremental updates within a PDF -- 0
    /// is the first update, 1 is the second, etc. The final version of the PDF
    /// (e.g. the last update) does not have an incremental update number.
    ///
    /// This value is populated with the parse incremental updates feature is
    /// selected in the PDFParser.
    INCREMENTAL_UPDATE_NUMBER = Property::composite(
        &Property::internal_integer("pdf:incremental-update-number"),
        std::slice::from_ref(&*tika_core_properties::VERSION_NUMBER),
    );
    /// Incremental updates as extracted by the StartXRefScanner. See that
    /// class for limitations.
    PDF_INCREMENTAL_UPDATE_COUNT = Property::composite(
        &Property::external_integer("pdf:incremental-update-count"),
        std::slice::from_ref(&*tika_core_properties::VERSION_COUNT),
    );
    /// This counts the number of pages that would have been OCR'd or were
    /// OCR'd depending on the OCR settings. If NO_OCR is selected, this will
    OCR_PAGE_COUNT = Property::external_integer("pdf:ocr-page-count");
    /// When javascript is stored in the names tree, there's a name associated
    /// with that script. This is that name. When javascript is stored in an
    /// action, there is no name, and this metadata will not be populated.
    JS_NAME = Property::internal_text("pdf:js-name");
}
