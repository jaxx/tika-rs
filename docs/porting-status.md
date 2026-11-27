# Porting status

**Next:** Phase 1 — `utils/TikaDates.java` + `utils/DateUtils.java`, then the date accessors on `Metadata` (with `TikaDatesTest`, `MetadataZonelessDateTest`, and the pending date tests listed below).

Status: `todo` · `wip` · `done` · `skip` (with reason). Paths are relative to
`tika-core/src/main/java/org/apache/tika/` unless shown otherwise.
"Deviations" lists every intentional behaviour difference from Java.

## Phase 1 — core types

| Java | Rust | Status | Tests | Deviations |
|------|------|--------|-------|------------|
| `mime/MediaType.java` | `tika_core::mime::MediaType` | done | `MediaTypeTest` (all 9) + 2 extra | no intern cache (`SIMPLE_TYPES`), perf only; `set(...)` helpers dropped (use `collect`); `MediaType(type, Charset)` → `with_param("charset", name)`; `parse` returns `Option` |
| `mime/MediaTypeRegistry.java` | `tika_core::mime::MediaTypeRegistry` | done | new tests (no Java test class) | `get_default_registry` waits for phase 2 |
| `metadata/Property.java`, `PropertyTypeException.java` | `tika_core::metadata::{Property, PropertyType, ValueType}` | done | `PropertyTest` (6/6), `PropertyReservedNameTest` (10/10) + 2 extra | exceptions are panics with Java messages; `composite` takes `&[Property]` (no null secondaries); `reserved_*` and `mint_unregistered` are `pub` (package-private in Java; the name checks still apply) |
| `metadata/ReservedNamespaces.java` | `metadata::is_tika_native` | done | via guard tests | — |
| `metadata/KeyPrefix.java` | `metadata::{KeyPrefix, Provenance}` | done | `KeyPrefixTest` (12/13) + 1 extra | `testRejectsNullPrefix` n/a (no null); `registered()` returns a `Vec` |
| `metadata/writelimiter/MetadataWriteLimiter.java` + `Metadata.AcceptAllLimiter` | `metadata::{MetadataWriteLimiter, AcceptAllLimiter, MetadataData}` | done | via `TestMetadata` limiter tests | trait gains `box_clone` so `Metadata: Clone` |
| `metadata/writelimiter/StandardMetadataLimiter*.java` | | todo | `MetadataPutAllTest#testLimiterCapsValuesWithoutThrowing` pending | |
| `metadata/Metadata.java` (non-date) | `metadata::Metadata` | done | `TestMetadata` (20/23), `MetadataInternalKeyGuardTest` (14/15), `MetadataKeyPrefixRouteTest` (6/9), `MetadataPutAllTest` (5/8), `MetadataTypedAccessorsTest` (13/13) + 4 extra | insertion-ordered names; `newInstance(ParseContext)` waits for ParseContext; protected `add(String,String[])` not ported (unused); `get_int_values`/`get_long_values` return `Result` instead of throwing `NumberFormatException`; `java_parse_double` has no hex floats; `MetadataWellFormedTest` n/a (lone surrogates impossible in `str`); skipped as n/a: null-argument tests, `equals(null)`, self-`putAll`. **Pending (dates slice):** `getDate`/`set(Date)`/`set(Calendar)`/`add(Calendar)`/`add(KeyPrefix, Instant)`, `TestMetadata#testGetSetDate`, `#testGetSetDateUnspecifiedTimezone`, `#testMultithreadedDates`, `MetadataKeyPrefixRouteTest#testInstant*` (2) |
| `metadata/TikaCoreProperties.java` | `metadata::tika_core_properties` | done | parity: every `tk:` key in rmeta goldens is registered | `EmbeddedResourceType` is an enum with Java `toString` names |
| `metadata/{DublinCore,Office,XMP,Geographic,OfficeOpenXMLExtended,HttpHeaders,TIFF,XMPDM}.java` | `metadata::{dublin_core, office, xmp, geographic, office_open_xml_extended, http_headers, tiff, xmpdm}` | done | via Metadata tests | — |
| other `metadata/*` constant interfaces (PDF, OfficeOpenXMLCore, MAPI, ...) | | todo | | port with the parser that needs them |
| `utils/TikaDates.java`, `utils/DateUtils.java` | | todo | `TikaDatesTest` | |
| `exception/*` | | todo | | |
| `io/TikaInputStream.java` | | todo | `TikaInputStreamTest` | |

## Phase 2 — type detection

| Java | Rust | Status | Tests | Deviations |
|------|------|--------|-------|------------|
| `mime/MimeType.java` | | todo | | |
| `mime/Clause`, `AndClause`, `OrClause`, `MinShouldMatchClause`, `Magic`, `MagicMatch` | | todo | | |
| `detect/MagicDetector.java` | | todo | `MagicDetectorTest` | |
| `mime/Patterns.java` | | todo | `PatternsTest` | |
| `mime/MimeTypesReader.java`, `MimeTypesFactory.java` | | todo | `MimeTypesReaderTest` | |
| `mime/MimeTypes.java` | | todo | `MimeDetectionTest` | |
| `detect/TextDetector`, `TextStatistics`, `TextBinaryClassifier` | | todo | | |
| `detect/XmlRootExtractor.java` | | todo | | |
| `detect/DefaultDetector`, `CompositeDetector`, `NameDetector`, `ZeroSizeFileDetector` | | todo | | |

Later phases get their tables when they start (see `PLAN.md`).
