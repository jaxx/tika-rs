// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.OneNote`.
//!
//! OneNote file-header and revision metadata. Key suffixes are the
//! [MS-ONESTORE]/[MS-FSSHTTPB] field names verbatim (external-standard
//! spellings), under the `onenote:` namespace, except the GUID keys below,
//! which are projected from the source object that carries the value (the
//! section file identity, or a NotebookManagementEntityGuid keyed by the
//! carrying object's JCID). Previously these were minted per parse via the
//! registering Property factories (TIKA-4816 round-3 review: per-record
//! global-lock interning); a bounded, spec-defined vocabulary belongs in
//! curated constants.
//!
//! The GUID bags (pageGuids, pageSeriesGuids, pageNodeGuids,
//! conflictPageGuids) are unordered, deduplicated, lexically sorted
//! inventories: do not join them positionally to each other or to page
//! content, and do not treat values as unique across files. Page order and
//! page-to-content association are available only through the FSSHTTPB XHTML
//! output, where each recognized page is wrapped in a div whose id is the page
//! GUID when one was recovered (fallback content can be unwrapped).

use super::Property;

pub const PREFIX: &str = "onenote:";

properties! {
    BUILD_NUMBER_CREATED = Property::external_text("onenote:buildNumberCreated");
    BUILD_NUMBER_LAST_WROTE_TO_FILE = Property::external_text("onenote:buildNumberLastWroteToFile");
    BUILD_NUMBER_NEWEST_WRITTEN = Property::external_text("onenote:buildNumberNewestWritten");
    BUILD_NUMBER_OLDEST_WRITTEN = Property::external_text("onenote:buildNumberOldestWritten");
    CB_EXPECTED_FILE_LENGTH = Property::external_text("onenote:cbExpectedFileLength");
    CB_FREE_SPACE_IN_FREE_CHUNK_LIST = Property::external_text("onenote:cbFreeSpaceInFreeChunkList");
    CB_LEGACY_EXPECTED_FILE_LENGTH = Property::external_text("onenote:cbLegacyExpectedFileLength");
    CB_LEGACY_FREE_SPACE_IN_FREE_CHUNK_LIST = Property::external_text("onenote:cbLegacyFreeSpaceInFreeChunkList");
    CRC_NAME = Property::external_text("onenote:crcName");
    C_TRANSACTIONS_IN_LOG = Property::external_text("onenote:cTransactionsInLog");
    FFV_LAST_CODE_THAT_WROTE_TO_THIS_FILE = Property::external_text("onenote:ffvLastCodeThatWroteToThisFile");
    FFV_NEWEST_CODE_THAT_HAS_WRITTEN_TO_THIS_FILE = Property::external_text("onenote:ffvNewestCodeThatHasWrittenToThisFile");
    FFV_OLDEST_CODE_THAT_HAS_WRITTEN_TO_THIS_FILE = Property::external_text("onenote:ffvOldestCodeThatHasWrittenToThisFile");
    FFV_OLDEST_CODE_THAT_MAY_READ_THIS_FILE = Property::external_text("onenote:ffvOldestCodeThatMayReadThisFile");
    GRF_DEBUG_LOG_FLAGS = Property::external_text("onenote:grfDebugLogFlags");
    N_FILE_VERSION_GENERATION = Property::external_text("onenote:nFileVersionGeneration");
    RGB_PLACEHOLDER = Property::external_text("onenote:rgbPlaceholder");
    MOST_RECENT_AUTHORS = Property::external_text_bag("onenote:mostRecentAuthors");
    ORIGINAL_AUTHORS = Property::external_text_bag("onenote:originalAuthors");
    /// GUID of the section file: guidFile from the classic header, or the
    /// first FileIdentityGuid property found in a newer-format package.
    SECTION_GUID = Property::external_text("onenote:sectionGuid");
    /// GUIDs of jcidPageMetadata (0x30) objects. Classic parsing records only
    /// pages referenced via MetaDataObjectsAboveGraphSpace; FSSHTTPB fallback
    /// walks may still include older copies.
    PAGE_GUIDS = Property::external_text_bag("onenote:pageGuids");
    /// GUIDs of jcidPageSeriesNode (0x08) objects.
    PAGE_SERIES_GUIDS = Property::external_text_bag("onenote:pageSeriesGuids");
    /// GUIDs of jcidPageNode (0x0B) objects; source-object identifiers, not
    /// cross-file page keys.
    PAGE_NODE_GUIDS = Property::external_text_bag("onenote:pageNodeGuids");
    /// GUIDs of jcidConflictPageMetadata (0x38) objects.
    CONFLICT_PAGE_GUIDS = Property::external_text_bag("onenote:conflictPageGuids");
    CREATION_TIMESTAMP = Property::external_text("onenote:creationTimestamp");
    LAST_MODIFIED_TIMESTAMP = Property::external_text("onenote:lastModifiedTimestamp");
}
