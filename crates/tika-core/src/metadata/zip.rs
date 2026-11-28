// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.Zip`.
//!
//! ZIP file properties collection.

use super::Property;

pub const ZIP_PREFIX: &str = "zip:";

properties! {
    /// Set by the detector to indicate whether it successfully opened the ZIP
    /// as a ZipFile. If true, the ZipFile is available via
    /// TikaInputStream.getOpenContainer(). If false, ZipFile failed to open
    /// (truncated, corrupt, etc.) and parser should use streaming.
    DETECTOR_ZIPFILE_OPENED = Property::internal_boolean("zip:detector-zip-file-opened");
    /// Set by the detector to indicate whether streaming required
    /// DATA_DESCRIPTOR support. If true, parser should start streaming with
    /// allowStoredEntriesWithDataDescriptor=true.
    DETECTOR_DATA_DESCRIPTOR_REQUIRED = Property::internal_boolean("zip:detector-data-descriptor-required");
    /// Set to true if the ZIP file was salvaged (rebuilt from a
    /// corrupt/truncated original). This indicates that the ZIP could not be
    /// opened directly and was repaired by streaming through the local headers
    /// and reconstructing a valid ZIP structure.
    SALVAGED = Property::internal_boolean("zip:salvaged");
    /// Comment associated with a ZIP entry.
    COMMENT = Property::external_text("zip:comment");
    /// Compression method used for the entry (0=stored, 8=deflated, etc.).
    COMPRESSION_METHOD = Property::external_integer("zip:compression-method");
    /// Compressed size of the entry in bytes.
    COMPRESSED_SIZE = Property::external_text("zip:compressed-size");
    /// Uncompressed size of the entry in bytes.
    UNCOMPRESSED_SIZE = Property::external_text("zip:uncompressed-size");
    /// CRC-32 checksum of the uncompressed entry data.
    CRC32 = Property::external_text("zip:crc32");
    /// Unix file mode/permissions for the entry.
    UNIX_MODE = Property::external_integer("zip:unix-mode");
    /// Platform that created the entry (0=MS-DOS, 3=Unix, etc.).
    PLATFORM = Property::external_integer("zip:platform");
    /// Version of ZIP specification used to create the entry.
    VERSION_MADE_BY = Property::external_integer("zip:version-made-by");
    /// Whether the entry is encrypted.
    ENCRYPTED = Property::external_boolean("zip:encrypted");
    /// Result of the integrity check comparing central directory to local
    /// headers. Values: "PASS" (no issues), "FAIL" (issues found), "PARTIAL"
    /// (only duplicate check done).
    INTEGRITY_CHECK_RESULT = Property::internal_text("zip:integrity-check-result");
    /// Entry names that appear multiple times in the local headers
    /// (streaming). Duplicate entries are a potential attack vector.
    DUPLICATE_ENTRY_NAMES = Property::internal_text_bag("zip:duplicate-entry-names");
    /// Entry names that exist in central directory but not in local headers.
    CENTRAL_DIRECTORY_ONLY_ENTRIES = Property::internal_text_bag("zip:central-directory-only-entries");
    /// Entry names that exist in local headers but not in central directory.
    /// These are "hidden" entries that some tools won't see.
    LOCAL_HEADER_ONLY_ENTRIES = Property::internal_text_bag("zip:local-header-only-entries");
}
