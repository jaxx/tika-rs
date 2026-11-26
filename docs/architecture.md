# Architecture: Java → Rust mapping

How Tika's Java concepts land in Rust. Consult this before porting a class;
when you make a new mapping decision, add it here (one place, one rule).

## Workspace layout

```
crates/
  tika-core/            # org.apache.tika.{mime,metadata,detect,parser,sax,io,exception,...}
  tika-parser-<family>/ # one crate per Java parser module (text, html, pkg, microsoft, pdf, ...)
  tika-parsers-standard/# facade: cargo features enable families, builds DefaultParser
  tika-cli/             # tika-app  (binary name: tika-rs)
  tika-server/          # tika-server (phase 11)
```

Rust module paths mirror Java packages: `org.apache.tika.mime.MediaType` →
`tika_core::mime::MediaType`, file `crates/tika-core/src/mime/media_type.rs`.

## Type mapping

| Java | Rust |
|------|------|
| `MediaType` (immutable, interned) | `MediaType` value type: `Clone + Eq + Ord + Hash`, `Display` |
| `static final MediaType X` | `pub static X: LazyLock<MediaType>` |
| method returning `null` | `Option<T>` |
| checked exceptions (`TikaException`, `IOException`, `SAXException`) | `tika_core::error::TikaError` (thiserror), `type Result<T>` |
| `TikaInputStream` mark/reset | `TikaInput`: `peek(n)` for detection, `Read + Seek`, spills to a temp file when a parser needs a path |
| `Metadata` (multi-valued string map) | `Metadata`: insertion-ordered `name → Vec<String>`; `Property` consts keep Java key strings exactly |
| SAX `ContentHandler` + `XHTMLContentHandler` | `ContentHandler` trait (start/end element, characters) + `XhtmlWriter` helper; output handlers (text, xml, html, markdown) implement the trait |
| `ParseContext` (class → object map) | `ParseContext` backed by a type map (`TypeId → Box<dyn Any>`) |
| `Parser` interface | `trait Parser: Send + Sync { fn supported_types(&self, &ParseContext) -> ...; fn parse(&self, &mut TikaInput, &mut dyn ContentHandler, &mut Metadata, &ParseContext) -> Result<()> }` |
| SPI / service-loader discovery | explicit registration in `tika-parsers-standard`, gated by cargo features |
| `synchronized`, mutable singletons | build once, share immutably (`OnceLock`, `Arc`) |
| Java regex | `regex` crate; translate Java-only syntax by hand (see below) |
| JSON config (Tika 4.x) | `serde` structs (phase 3+) |

## Translation gotchas

- **Java `String.trim()`** strips every char `<= U+0020`, not Unicode
  whitespace → use `util::java_trim`.
- **Java regex `\s`** is ASCII `[ \t\n\x0B\f\r]`; Rust's is Unicode → spell
  the class out.
- **Java regex `\cX`** is a control char (`X ^ 0x40`), and inside a class it
  consumes the next char — `[^\c\(...]` excludes U+001C, not a backslash.
  Port the *effective* set and leave a comment.
- **`String.compareTo`** is UTF-16 order; Rust `str` order is byte order.
  Identical for BMP-only text; flag it where non-BMP sort order matters.
- **`Locale.ENGLISH` lowercasing** → `str::to_lowercase`.
- Byte arithmetic: Java `byte` is signed; mask with `& 0xFF` disappears in
  Rust since we use `u8`.

## Data files

Tika's resource files (`tika-mimetypes.xml`, etc.) are copied verbatim into
the owning crate's `resources/` and embedded with `include_str!`, parsed once
on first use. Never hand-edit a copied resource; re-copy from upstream.

## Licensing

Tika is Apache-2.0; this port is a derivative work under the same license.
Each source file starts with `// SPDX-License-Identifier: Apache-2.0`.
`NOTICE` credits Apache Tika.
