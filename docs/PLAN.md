# tika-rs porting plan

Port of [Apache Tika](https://tika.apache.org/) (Java, 4.x line, source at
`C:\projects\claude\tika`) to Rust, one vertical slice at a time. Every slice
ends with ported tests passing and `docs/porting-status.md` updated.

## Principles

1. **Core outward.** Types → detection → parse framework → CLI → parsers.
   Nothing is built on an unported dependency.
2. **Java tests are the oracle.** Each Java class is ported together with its
   JUnit test; the Rust test keeps the Java method name (snake_cased) so the
   two can be diffed. Behavioural deviations are written down, never silent.
3. **Faithful first, idiomatic API.** Keep Java's *behaviour* (detection
   order, metadata keys, XHTML output shape) exact; shape the *API* the Rust
   way (`Result`, ownership, traits, no global mutable state).
4. **Reuse mature crates for format internals** (zip, cfb, quick-xml,
   html5ever, encoding_rs, lopdf, ...). Port Tika's *glue*, not POI/PDFBox.
5. **Small slices.** A slice is one Java class or a tight cluster (≈ one PR).

## Phases

| # | Phase | Java source | Exit criterion |
|---|-------|-------------|----------------|
| 0 | Foundations | — | workspace builds; `fmt`/`clippy -D warnings`/`test` clean; docs + skills in place |
| 1 | Core types | `tika-core/.../mime/MediaType*`, `metadata/*`, `exception/*`, `io/TikaInputStream` | `MediaTypeTest`, `MetadataTest`, `TikaInputStreamTest` ported and green |
| 2 | Type detection | `mime/*` (reader, magic, patterns), `detect/*` (TextDetector, XmlRootExtractor, DefaultDetector, NameDetector, ZeroSizeFileDetector) | `MimeTypesReaderTest`, `MimeDetectionTest`, `PatternsTest` green against the real `tika-mimetypes.xml` |
| 3 | Parse framework | `parser/Parser`, `ParseContext`, `CompositeParser`, `AutoDetectParser`, `sax/*` (XHTMLContentHandler, BodyContentHandler, ToText/ToXML/ToHTML, WriteLimit), `extractor/*` (embedded docs), `RecursiveParserWrapper` | a mock parser drives every handler; output matches Java test strings |
| 4 | CLI MVP | `tika-app/.../TikaCLI` | `tika-rs --detect/--text/--metadata/--json/--xml/--html/-J <file>` |
| 5 | Text family | `tika-parser-text-module` (TXT, CSV, Markdown, Strings, Subtitle), charset detection (`tika-encoding-detectors`) | module tests green on copied fixtures |
| 6 | Markup | `tika-parser-html-module`, `tika-parser-xml-module` | module tests green |
| 7 | Containers | `tika-parser-pkg-module`, `tika-parser-zip-commons` (zip, tar, gz, bz2, xz, 7z) | embedded-document recursion works end-to-end via `-J` |
| 8 | Office | `tika-parser-microsoft-module` (OOXML first, then OLE2 doc/xls/ppt, msg), `tika-parser-miscoffice-module` (ODF, RTF) | per-format tests green |
| 9 | PDF | `tika-parser-pdf-module` | text + metadata tests green (no OCR) |
| 10 | Media & misc | image, audio/video, mail, font, apple, code, crypto, news, webarchive, cad modules | per-module |
| 11 | Server | `tika-server` (axum; `/tika`, `/rmeta`, `/detect`, `/meta`, `/unpack`) | server endpoint tests ported |
| 12 | Later / optional | pipes, langdetect, eval, OCR (tesseract CLI), serialization, fuzzing (`cargo-fuzz`) | decided per item |

Out of scope until explicitly picked up: tika-grpc, tika-ml/inference,
tika-translate, tika-bundles, tika-java7, emitters/fetchers for cloud stores.

## Parity check

Two oracles, both required where they apply:

1. **Ported JUnit assertions**: unit-level behaviour.
2. **Goldens** ([`golden/`](../golden/README.md)): outputs of Java Tika
   built in Docker from the exact checkout we port, over every
   `test-documents` corpus. Detection goldens (all 1,218 files) gate
   phase 2: `mimetypes` columns for `MimeTypes`, the `default` column once
   container detectors land. rmeta (`-J -x`) goldens gate each parser phase.

Parity tests ratchet: mismatches still pending are listed explicitly in the
test, a new mismatch fails, and an entry that starts matching must be removed.

## Current position

Tracked in [`porting-status.md`](porting-status.md) — the "Next" line at the
top is the single source of truth for what to port next.
