# Porting status

**Next:** Phase 1 — `io/` (5.3k lines, 21 test classes), in slices: (1) leaf utilities `EndianUtils`, `FilenameUtils`, `BoundedInputStream`, `LookaheadInputStream`, `TailStream` with their tests; (2) `TikaInputStream` and its sources (`TikaInputSource`, `ByteArraySource`, `FileSource`, `CachingSource`, `ReopenableSource`, `StreamCache`, `TemporaryResources`, budgets) with `TikaInputStreamTest` and friends.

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
| `metadata/writelimiter/StandardMetadataLimiter.java`, `StandardMetadataLimiterFactory.java`, `MetadataWriteLimiterFactory.java` | `metadata::write_limiter::{StandardMetadataLimiter, StandardMetadataLimiterFactory, ALWAYS_SET_FIELDS, ALWAYS_ADD_FIELDS}`, `metadata::MetadataWriteLimiterFactory` | done | `StandardMetadataLimiterTest` (tika-serialization; 11/15) + 2 extra, `MetadataPutAllTest#testLimiterCapsValuesWithoutThrowing` | **pending later phases:** `testMetadataFactoryConfig`, `testMetadataFactoryFieldsConfig`, `testExclude` (config loader + mock parser); `testMinSizeForAlwaysInclude` uses a 146-char stand-in until the MimeTypes registry exists (phase 2). `testNullKeys` n/a. A null `add` value is a no-op (Java can store a null array element); `i64` arithmetic (no Java `int` wrap); `tightened_to` returns a clone instead of `this`; `Display` prints the field sets sorted (Java: `HashSet` order); the factory's `@TikaComponent` config hook waits for config (phase 3) |
| `metadata/AccessPermissions.java` | `metadata::access_permissions` | done | via limiter tests | — |
| `metadata/Metadata.java` | `metadata::Metadata` | done | `TestMetadata` (23/23), `MetadataInternalKeyGuardTest` (14/15), `MetadataKeyPrefixRouteTest` (8/9), `MetadataPutAllTest` (6/8), `MetadataTypedAccessorsTest` (13/13), `MetadataZonelessDateTest` (2/2) + 4 extra | insertion-ordered names; `newInstance(ParseContext)` waits for ParseContext; protected `add(String,String[])` not ported (unused); `get_int_values`/`get_long_values` return `Result` instead of throwing `NumberFormatException`; `java_parse_double` has no hex floats; `MetadataWellFormedTest` n/a (lone surrogates impossible in `str`); skipped as n/a: null-argument tests, `equals(null)`, self-`putAll`. Dates: `getDate` → `get_date` returning `Instant` (Java `Date`); `set(Property, Date)` and `set(Property, Calendar)` → one `set_date(&Property, impl Into<Option<Instant>>)`; `add(Property, Calendar)` → `add_date(&Property, Instant)` (null calendar not ported: Java would append a null value); `add(KeyPrefix, String, Instant)` → `add_prefixed_instant`. `testMultithreadedDates` uses an LCG for `Random.nextInt` |
| `metadata/TikaCoreProperties.java` | `metadata::tika_core_properties` | done | parity: every `tk:` key in rmeta goldens is registered | `EmbeddedResourceType` is an enum with Java `toString` names |
| `metadata/{DublinCore,Office,XMP,Geographic,OfficeOpenXMLExtended,HttpHeaders,TIFF,XMPDM}.java` | `metadata::{dublin_core, office, xmp, geographic, office_open_xml_extended, http_headers, tiff, xmpdm}` | done | via Metadata tests | — |
| other `metadata/*` constant interfaces (PDF, OfficeOpenXMLCore, MAPI, ...) | | todo | | port with the parser that needs them |
| `utils/TikaDates.java`, `utils/DateUtils.java` | `tika_core::utils::{tika_dates, date_utils}` | done | `TikaDatesTest` (16/16) + 2 extra; parity: every DATE-property value in rmeta goldens is a fixed point of `to_metadata_string_keep_partial` | free functions (`TikaDates` is static; `DateUtils.tryToParse` was an instance method); `Date`/`Calendar` → `Instant`; nullable `String` → `impl Into<Option<&str>>`; regexes translated (ASCII `\d`/`\s`, Java `$` before a final terminator, ISO `\5`/lookbehind → post-match check, `AFTER_OFFSET` lookahead → negated class); first-char `Character.isDigit`/`isLetter`/`charAt` checks are ASCII byte checks (differ only on non-ASCII input, which every family rejects); JVM default-zone test setup n/a |
| `java.time.{Instant, LocalDateTime, ZoneOffset}` (JDK) | `tika_core::java::time` | done | unit tests in module | only what Tika uses: `LocalDateTime` has no fraction; `Instant::parse` accepts the `Instant.toString` forms only |
| `exception/*` (14 classes) + `utils/ExceptionUtils` header form | `tika_core::error::{TikaError, Result, EmbeddedLimitType, IgnoreZeroByteFile, is_write_limit_reached, throw_if_write_limit_reached}` | done | no Java test class; `ParsingEmbeddedDocumentExtractorTimeoutTest#testChildTimeoutMessageReportsRequestedAndGranted` + 7 tests of messages, hierarchy, causes | one enum, Java classes → variants, `instanceof` → `is_*_exception()`; unchecked `EmbeddedLimitReached`/`TempLimitReached` are `Result` errors, not panics; `RuntimeSAXException` n/a (wrapper); `throw_if_write_limit_reached` returns an equal new error (Java rethrows the same object); `with_source` panics on kinds whose Java class takes no cause; `ExceptionUtils.format` (stack traces, redaction) waits for `ParseContext`/`ExceptionReporting` — parity compares only the trace header (`java_to_string`) |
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
