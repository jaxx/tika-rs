# Porting status

**Next:** Phase 1 — `metadata/Metadata.java` + `Property.java` + `TikaCoreProperties.java` (with `MetadataTest`).

Status: `todo` · `wip` · `done` · `skip` (with reason). Paths are relative to
`tika-core/src/main/java/org/apache/tika/` unless shown otherwise.
"Deviations" lists every intentional behaviour difference from Java.

## Phase 1 — core types

| Java | Rust | Status | Tests | Deviations |
|------|------|--------|-------|------------|
| `mime/MediaType.java` | `tika_core::mime::MediaType` | done | `MediaTypeTest` (all 9) + 2 extra | no intern cache (`SIMPLE_TYPES`), perf only; `set(...)` helpers dropped (use `collect`); `MediaType(type, Charset)` → `with_param("charset", name)`; `parse` returns `Option` |
| `mime/MediaTypeRegistry.java` | `tika_core::mime::MediaTypeRegistry` | done | new tests (no Java test class) | `get_default_registry` waits for phase 2 |
| `metadata/Property.java` | | todo | | |
| `metadata/Metadata.java` | | todo | `MetadataTest` | |
| `metadata/TikaCoreProperties.java` + other `metadata/*` interfaces | | todo | | |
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
