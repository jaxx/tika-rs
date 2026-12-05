# Architecture: Java → Rust mapping

How Tika's Java concepts land in Rust. Consult this before porting a class;
when you make a new mapping decision, add it here (one place, one rule).

## Workspace layout

```
crates/
  tika-core/            # org.apache.tika.{mime,metadata,detect,parser,sax,io,exception,...}
  tika-parser-<family>/ # one crate per Java parser module (text, html, pkg, microsoft, pdf, ...)
  tika-parsers-standard/# facade: cargo features enable families, builds DefaultParser
  tika-serialization/   # tika-serialization (JSON for metadata; config deserialization later)
  tika-parser-digest-commons/ # tika-parser-digest-commons (CommonsDigester for --digest)
  tika-encoding-detector-<name>/ # tika-encoding-detectors/tika-encoding-detector-<name> (html, mojibuster, ...)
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
| checked exceptions (`TikaException` and subclasses, `IOException`, `SAXException`) and Tika's data-dependent unchecked ones (`EmbeddedLimitReachedException`, `TempLimitReachedException`) | one `tika_core::error::TikaError` enum (thiserror), `error::Result<T>`; `instanceof` → `is_tika_exception()` / `is_io_exception()` / `is_sax_exception()`; a Java cause → `.with_source(e)`; class name and `toString` for stored traces → `java_class_name()` / `java_to_string()` |
| `java.io.InputStream` (read/skip/available/mark/reset/close contract) | `tika_core::java::io::InputStream` trait over `std::io::Read`: Java `-1` = `Ok(0)` on a non-empty buffer, `read()` = `read_byte()` (`None` = `-1`), the rest are trait methods with Java's defaults; a port overrides exactly what its Java class overrides. `ByteArrayInputStream`, `ReadInputStream` (any `Read`), `io_utils_skip` (commons-io) live beside it |
| `TikaInputStream` and its sources | `tika_core::io::TikaInputStream` owns a `Box<dyn TikaInputSource>` (a trait over `java::io::InputStream`, one impl per Java source class); mark/reset/peek/rewind as in Java. JDK `BufferedInputStream`/`BufferedOutputStream`/`FileInputStream`/`Files.createTemp*` are ported faithfully in `java::io` because mark-limit and re-open counts depend on them |
| Java object shared by several owners and closed by any of them (`TemporaryResources`, `StreamCache`, a cache's memory buffer, `SeekableByteChannel`) | `Clone` handle over `Arc<Mutex<_>>`; `.same()` for identity. Closers registered in a `TemporaryResources` hold only a `Weak`, so there are no cycles; an open channel holds a strong `Arc` to what it pins |
| `close()` that releases a budget or deletes files | `close()` stays an explicit, idempotent method returning `io::Result`; `Drop` also runs it (try-with-resources). A `close_shield` only affects explicit `close()`; `Drop` always closes |
| `java.io.Closeable` list closed in order, first failure thrown, rest suppressed | `temporary_resources::Closer` (`close(f)` per resource, then `finish()`): first `Err` returned or first panic resumed; later ones are logged (`log::warn!`), since Rust has no suppressed exceptions |
| unchecked `TikaException` thrown through an `InputStream` (`TempLimitReachedException`) | carried inside `io::Error::other(TikaError)` via `TikaError::into_io_error()`; `From<io::Error> for TikaError` unwraps it, `TikaError::carried_by(&e)` inspects it |
| `catch (IOException e)` that an unchecked exception carried in an `io::Error` passes through (`TempLimitReachedException` through `ZipSalvager`, the zip detectors) | test `TikaError::carried_by(&e)` before swallowing or recovering, and return the error |
| a container both left as the stream's open container and handed to the caller (`ZipSalvager.tryToOpenZipFile`; the detector's `getOpenContainer() != zip` check) | `Arc<T>` as the container (`tis.open_container::<Arc<T>>()`), a clone returned; identity is `Arc::ptr_eq`; `addCloseableResource(obj)` is a closer that owns a clone |
| a stream writing back into the caller's `Metadata` (`CachingSource` stamping `Content-Length`) | deferred: the source records the value (`take_pending_content_length`), the caller applies it with `TikaInputStream::sync_metadata(&mut Metadata)`, which keeps Java's "only if blank" rule. No `&mut Metadata` is held across a stream's life. A content handler that writes into the caller's `Metadata` (`PhoneExtractingContentHandler`) does the same: it queues the values and the caller applies them with the handler's `sync_metadata(&mut Metadata)` after the parse |
| read-only `ByteBuffer` view (`asReadOnlyBuffer`) | `ContentView`, which derefs to `&[u8]`; read-only by type |
| `java.io.File` / `URL` / `URI` factories | `Path` only; `file:` URLs → `from_path`. Network URLs are out of scope |
| wrapper stream that must rewind its source on `close()` (`LookaheadInputStream`) | borrows `&mut S`; `close()` rewinds, and `Drop` calls it (try-with-resources) |
| `Metadata` (multi-valued string map) | `Metadata`: insertion-ordered `name → Vec<String>`; `Property` consts keep Java key strings exactly |
| `ParseContext` (class → object map) | `parser::ParseContext`: `TypeId → Arc<dyn Any + Send + Sync>`; the key is the Rust type, and an interface key is its handle type (`context.set(Some(Arc<dyn Trait>))`); values are shared, as Java shares references |
| `Detector` interface | `trait Detector: Debug + Send + Sync { fn detect(&self, Option<&mut TikaInputStream>, &mut Metadata, &ParseContext) -> io::Result<MediaType> }`; a detector that reads leaves the stream where it was (`mark`/`reset`) |
| `Parser` interface | `trait Parser: Send + Sync { fn get_supported_types(&self, &ParseContext) -> BTreeSet<MediaType>; fn parse(&self, &mut TikaInputStream, &mut dyn ContentHandler, &mut Metadata, &mut ParseContext) -> Result<(), TikaError> }`, shared as `Arc<dyn Parser>`; decorators answer `wrapped_parser()`, composites `component_parsers()`, Java marker interfaces become `is_...()` methods (`is_content_enricher`, `is_stateful`, `is_default_parser`), and an interface or class a caller needs as itself becomes an `as_...()` method returning `Option<&dyn Trait>` or `Option<&Type>` (`as_text_recognizer`, `as_content_enricher`, `as_mime_filtering_decorator`); `instanceof` through decorators unwraps `wrapped_parser()` first |
| a class name that reaches output (`X-TIKA:Parsed-By`) | the component's `class_name()` returns the Java class name (`"org.apache.tika.parser.EmptyParser"`); the `type_name` default is for components with no Java twin |
| a parser extending `AbstractEncodingDetectorParser` | holds an `AbstractEncodingDetectorParser` field and returns it from `Parser::as_encoding_detector_parser()`; loaders fill it (`inject_encoding_detector`, `DefaultParser::with_encoding_detector`) — its own lazy default sees tika-core's detectors only, so tests pass the full chain |
| `reader.mark(limit)` … `reset()` to sniff the start of a text | read the window (as UTF-16 units when Java counts `char`s), then replay those chars before the rest of the reader |
| `catch (RuntimeException e)` around third-party code (`CompositeParser` around a parser) | `catch_unwind(AssertUnwindSafe(..))`; the panic becomes `TikaError::from_panic(payload)`: `TikaError::Runtime` as `java.lang.RuntimeException`, or as the class a `JavaRuntimeException` payload names (`std::panic::panic_any`, for a test double that throws a specific unchecked class) |
| a Java abstract class shared by reference across nested calls (`AbstractRecursiveParserWrapperHandler`) | a `Send + Sync` trait with `&self` methods, shared as `Arc<dyn Trait>`, a `base()` accessor for the abstract class's fields, and state behind a `Mutex`/atomics; a type a caller hands over as a `ContentHandler` answers an `as_...()` hook on `ContentHandler` for Java's `instanceof` |
| a stateless Java singleton (`INSTANCE`) used through an interface | `instance()` returning a shared `Arc<dyn Trait>` from a `LazyLock`, so identity (`assertSame`) is `Arc::ptr_eq` |
| a Java interface stored in the `ParseContext` (`context.set(Parser.class, p)`) | stored as the shared trait object: `context.set::<Arc<dyn Parser>>(Some(p))`, read with `get::<Arc<dyn Parser>>()` |
| a component that keeps a reference to the stream a parser is reading (`SecureContentHandler`) | it keeps a `StreamGauge` (`tis.gauge()`): a read-only shared view of the position and measured length |
| a Java subclass of a concrete parser (`AutoDetectParser extends CompositeParser`) | a wrapper struct holding the parent, with `as_composite()`; it implements `Parser` itself and delegates |
| exception tagged with its origin so a caller can rethrow it unwrapped (`TaggedSAXException`, `TaggedIOException`) | the origin gets a unique `u64` tag; SAX: `TikaError::TaggedSax { tag, cause }`; I/O: a `TaggedIoError` payload inside the `io::Error` (same kind and message) |
| SPI / service-loader discovery | explicit registration in `tika-parsers-standard`, gated by cargo features; a component that loads providers (`DefaultDetector`) takes them as an explicit list |
| class identity (`getClass().getName()`, exclude-by-class, `CompareUtils.compareClassName`) | a `class_name()` trait method defaulting to `std::any::type_name::<Self>()`; "Tika's own class" means a type in a `tika_*` crate |
| `new String(bytes, UTF_8)` / `URLDecoder.decode` where malformed input is possible | `java::lang::new_string_utf8` / `java::net::url_decode` (JDK replacement rules and messages), not `String::from_utf8_lossy` |
| `org.xml.sax.ContentHandler` and Tika's decorators | `sax::ContentHandler` trait: events return `SaxResult` (`Result<(), TikaError>`); `characters(&str)`; `toString()` → `as_string()`. Every event defaults to forwarding to `delegate()` (errors through `handle_exception`) or doing nothing without one, so a decorator subclass implements `delegate`/`delegate_ref` and overrides what Java overrides. Handlers hold `Box<dyn ContentHandler + 'a>`; a caller lends its own with `&mut handler` and reads it afterwards |
| Java subclass of a concrete handler (`ToHTMLContentHandler extends ToXMLContentHandler`) | wrap the parent and return it from `delegate()`; reach into its fields (same module) for what the override touches |
| output that depends on `HashMap` iteration order | `java::util::JavaHashMap` (Java's bucket order) |
| `java.io.Writer` sink | `java::io::Writer` trait (`write_str`, `flush`, `content()` for `StringWriter`'s `toString`) |
| `java.io.Reader` of text (`ParsingReader`) | `io::Read` giving UTF-8 bytes, plus `read_char() -> io::Result<Option<char>>` for `read()` |
| a background thread fed through a pipe (`PipedWriter`/`PipedReader`) | `std::thread` and a bounded `sync_channel` of text chunks; state the thread needs `&mut` (metadata, context) moves into it and comes back in the final message, as Java shares it while the thread runs |
| a service Java finds with its `ServiceLoader` at a call site (`DigestHelper`'s static `DefaultEmbeddedStreamTranslator`) | a value the caller puts in the `ParseContext` (`context.set(Some(DefaultEmbeddedStreamTranslator::with_translators(..)))`); absent means what Java finds with tika-core alone (usually nothing) |
| `MessageDigest.getInstance(name)` | `java::security::MessageDigest`: the JDK 21 `SUN` provider's names and aliases over the RustCrypto hashes |
| a Java abstract class whose protected fields subclasses share (`LanguageDetector.mixedLanguages`) | a trait with provided methods over a small settings struct the implementation holds and exposes (`settings()`, `settings_mut()`) |
| `String.format("%.Nf", x)` (any locale with `.` decimals) | `java::java_format_fixed(f64::from(x), N)`: half-up on the shortest decimal digits, as Java; Rust's `{:.N}` rounds the binary value half-to-even (`0.0625` → `0.062`, Java `0.063`) |
| live `Metadata` objects held past the call that gave them, and written later (inference units) | copies in shared handles (`Arc<Mutex<Metadata>>`) that the owner of the real metadata writes back when the writers are done; Java's identity tests become rules about id paths, documented where they are made |
| a handler that changes the caller's `Metadata` while an `XhtmlContentHandler` over the same object writes its head lazily (`JSoupParser`'s `HtmlHandler`) | the parser moves the metadata into an `Rc<RefCell<Metadata>>` shared by both (`XhtmlContentHandler::with_shared_metadata`) and writes it back into `&mut Metadata` when the parse ends, error or not |
| a language tag (`Locale.forLanguageTag`, `toLanguageTag`, `Locale.Builder`) | `java::locale::Locale`, checked against JDK 21 (`tests/fixtures/locale/jdk21.tsv`) |
| a charset name (`Charset.forName`, `isSupported`, `name()`, `aliases()`) | `java::nio::charset::Charset`: the JDK 21 names and aliases (`charsets.txt`, regenerated with `tools/charsets/Dump.java`), so name handling matches Java exactly |
| decoding bytes as text (`new String(bytes, cs)`, `InputStreamReader`, `CharsetDecoder`) | `Charset::decode` / `java::io::InputStreamReader` / `java::nio::decoder::CharsetDecoder`: JDK-ported UTF-8/16/32, JDK single-byte tables, `encoding_rs` for the multi-byte CJK charsets; never `encoding_rs` directly, whose labels mean WHATWG encodings (`ISO-8859-1` is windows-1252 there). Checked against JDK 21 (`tools/charsets/DecodeProbe.java`) |
| `java.io.Reader` over decoded bytes (`InputStreamReader`, `AutoDetectReader`, `new BufferedReader(reader)` in parsers) | `java::io::Reader` trait (`read_chars(out, max)`, `read_to_string`) |
| external processes (`ProcessBuilder`, `Process`, `ProcessHandle.descendants()`, `Thread.join(millis)` on a reader thread) | `&mut std::process::Command`, `Child`, `sysinfo` for the process tree (no `unsafe`), and a channel `recv_timeout` for the timed join; a timed `waitFor` polls `try_wait`; a JVM shutdown hook becomes an explicit function the application calls as it exits (`process_utils::destroy_registered`) |
| a Java test that runs an OS command (`sleep`, `true`) or a second JVM (`InputFileProbe`) | the test binary re-run as a probe (`tests/common/probe.rs`): a `probe` test selected with `--exact`, its instructions passed as `probe:` filter arguments, so the test also runs on Windows |
| overlay config bean with nullable fields (`RenderSettings`, `PagesConfig`: `over`, `defaults()`, create-if-unset `render()`) | a `Clone + PartialEq` value type with `Option` fields, `get_x() -> Option<..>`/`set_x(Option<..>)` (setters panic on invalid values), `over(Option<&Self>) -> Self`, and `x_mut() -> &mut X` for the create-if-unset accessor; layers never share state |
| small closed class hierarchy compared by identity (`sax.xpath.Matcher` and subclasses, `Matcher.FAIL`) | one enum shared as `Arc<Enum>`; singletons are `LazyLock<Arc<_>>` statics; `==` is `Arc::ptr_eq` |
| `protected` predicate a subclass overrides (`SafeContentHandler.isInvalid(int)`) | a `fn` pointer field set by an extra constructor (`with_validity`); the subclass wraps the parent and passes its own |
| Java `HashMap`-ordered `Metadata.names()` reaching output | `Metadata::java_names()` (`names()` stays insertion-ordered) |
| `synchronized`, mutable singletons | build once, share immutably (`OnceLock`, `Arc`) |
| Java regex written in Tika's code | `regex` crate; translate Java-only syntax by hand (see below) |
| back-reference to an owner that equals/orders/hashes by one key (`Magic`/`RootXML` → `MimeType`) | hold the key (`MediaType`); the owner is looked up through the registry |
| Java object that stays mutable after it is shared (`MimeTypes.forName` adding a type) | the mutable part behind an `RwLock`; getters return `Arc<T>` or a read-guard view (`RegistryRef`); building uses `&mut self` and `RwLock::get_mut` |
| SAX `DefaultHandler` over a trusted XML resource | quick-xml event loop that reproduces SAX's observable rules (raw qNames, attribute-value and line-end normalization, predefined and character references, CDATA as `characters`) |
| class meant to be subclassed (protected hooks such as `MimeTypesReader.handleGlobError`) | a `...Hooks` trait with default methods; protected state is passed in as a `&mut` view. An abstract class whose subclasses only fill in hooks (`AbstractMultipleParser`) is a generic `Abstract…<H: …Hooks>` with each subclass a hooks type and a type alias (`FallbackParser = AbstractMultipleParser<Fallback>`) |
| a protected factory method a parser's subclasses override to build their handler (`XMLParser.getContentHandler`) | a one-method trait (`XmlContentHandlerFactory`) that lends the caller's handler and the context for the parse (`&'a mut`) and returns `Box<dyn ContentHandler + 'a>`; the parse is a free function over `&dyn` that trait (`parse_xml`), each subclass a type implementing it and `Parser` |
| one caller's handler wrapped twice at once (`XMLParser`: an `XHTMLContentHandler` and a `TaggedContentHandler` over the same `handler`) | wrap it once and reach it again through the wrapper's `delegate()` chain (`xhtml.delegate()` → `SafeContentHandler`, its `delegate()` → the caller's) for the second wrapper's lifetime |
| a JAXP identity `TransformerHandler` writing SAX events as XML/HTML (`SAXTransformerFactory.newTransformerHandler`, `OutputKeys.METHOD`/`INDENT`/`ENCODING`) | `java::xml::TransformerHandler`: the JDK 21 xalan serializer's output (lazy start tags, indentation rules, escaping tables), checked by `tests/java_xml_serializer.rs` against `tools/xml/TransformerProbe.java` output |
| `java.net.URI` used only to test or take apart a string (`new URI(name).getPath()`) | `java::net::JavaUri::parse`: Java's acceptance rules, `Err(UriSyntaxError)` where Java throws; add accessors as needed |
| JDK XML parser run on untrusted bytes only to sniff a prolog (`XmlRootExtractor`) | a hand-written scanner that reproduces the JDK Xerces verdicts (what is fatal before the root); each rule it does not enforce is a deviation |
| Java system property read by library code (`tika.custom-mimetypes`) | environment variable, upper-cased, `.`/`-` → `_` (`TIKA_CUSTOM_MIMETYPES`); the Java name is kept as a constant |
| Java regex that is *data* (from `tika-mimetypes.xml`, config, users) matched against bytes | `java::regex::Latin1Regex` over `Latin1Text`: Java syntax and semantics (lookaround, backreferences, atomic groups, ASCII classes and case folding, Java line terminators) on fancy-regex |
| Java regex that is *data* matched against text (`Pattern.compile(cfg).matcher(line).find()`) | `java::regex::JavaRegex`: the same translation over all of Unicode; `find`/`find_at`/`matches`/`looking_at`, groups via `JavaMatch` (byte offsets). Never pass such a pattern to `regex`/fancy-regex directly: their `\w`, `\d`, `\s`, `\b`, `.`, `$` and `(?i)` are Unicode-aware where Java's are ASCII |
| `Integer.parseInt`, `Character.isDigit`/`isLetter`, `Character.UnicodeScript`, ... where Java's rules matter (Unicode digits and letters as JDK 21 has them, exact `NumberFormatException` messages) | `java::lang` (`is_digit`, `is_letter`, `UnicodeScript`: JDK 21 tables, not the `regex` crate's `\p{..}` or `char::is_alphabetic`) |
| JSON config (Tika 4.x) | `serde` structs (phase 3+) |
| unchecked exceptions marking programmer error (`IllegalArgumentException`, `PropertyTypeException`, `IllegalStateException`, NPE) | `panic!` with the Java message; checked and data-dependent failures → `Result` |
| interface of `Property` constants (`TikaCoreProperties`, `DublinCore`, ...) | module of `pub static X: LazyLock<Property>` declared with the `properties!` macro; aliases are `pub use` |
| global registry populated by class init (`Property.PROPERTIES`, `KeyPrefix.REGISTRY`) | `LazyLock<RwLock<HashMap>>`; lookups call `metadata::ensure_builtins()` first so every built-in constant is registered; never panic while holding the lock |
| Java reference identity (`==`, `assertSame`) on shared objects | `Arc` handle + `.same()` (`Arc::ptr_eq`) |
| context state that holds a caller's live object (a document's `Metadata` in `ParentMetadata`, `ParseHooks.Run`) | a copy taken when the state is entered (with the address kept only to test identity, never dereferenced); writes Java makes to the live object mid-parse are queued in the state and applied when the owner, which holds `&mut`, leaves it |
| a Java scope object (`AutoCloseable`) that flips per-parse state in the context and restores it on `close()` (`ContentEnrichers.Suspension`) | the state lives in the context as `Arc<State>` with atomic fields; the scope holds an `Arc` clone (so it does not borrow the context) and restores in `Drop`; `close(self)` is an explicit drop |
| overloads `get(String)` / `get(Property)` | generic read over `MetadataKey`; writes split by semantics: `set`/`add` (Property) vs `set_str`/`add_str` (raw name) |
| nullable `String` parameter | `impl Into<Option<&str>>` (accepts `"x"` or `None`) |
| `StringUtils.wellFormed` (lone-surrogate repair) | no-op: a Rust `str` cannot contain lone surrogates |
| Java std-library semantics (`String.trim`, `Double.toString`, ...) | `tika_core::java` helpers; `org.apache.tika.utils` is `tika_core::utils` |
| `java.time` (`Instant`, `LocalDateTime`, `ZoneOffset`) | `tika_core::java::time`: own minimal types with Java validation and `toString` forms (no date crate) |
| `java.util.Date` / `Calendar` parameters | `java::time::Instant` (Tika only uses their instant; there is no JVM default zone) |
| `throw` caught by the caller to mean "give up" (e.g. `DateTimeException` inside a parser) | inner `Result<Option<T>, E>`: `Err` = Java threw, `Ok(None)` = Java returned null; keeps "null → try next" distinct from "throw → abort" |

## Translation gotchas

- **Java `String.trim()`** strips every char `<= U+0020`, not Unicode
  whitespace → use `java::java_trim`.
- **Java regex `\s` and `\d`** are ASCII (`[ \t\n\x0B\f\r]`, `[0-9]`);
  Rust's are Unicode → spell the classes out.
- **Java regex `$`** (no MULTILINE) also matches before a final line
  terminator (`\n`, `\r\n`, `\r`, U+0085, U+2028, U+2029), and **`.`**
  excludes all of them. Where input can still contain one, emulate with
  an optional `(?P<eol>...)` group before `$` and put `${eol}` back in
  replacements (see `utils::tika_dates`).
- **Backreferences / lookaround** are not in the `regex` crate. Rewrite as
  a capture plus a post-match check, or a negated class, and prove in a
  comment that the accepted language and captures are unchanged.
- **Possessive quantifiers** (`X{n,m}+`, `X*+`) are not in the `regex`
  crate → fancy-regex with the atomic form `(?>X{n,m})` (same language),
  built with `backtrack_limit(usize::MAX)` (Java has no limit). Java's
  `\w` is ASCII (`[a-zA-Z0-9_]`), `\W` is its complement, `\p{Blank}` is
  `[ \t]`, and `(?i:..)` without `UNICODE_CASE` folds ASCII only → spell
  each letter as `[Aa]`, as fancy-regex folds Unicode (`ſ`, `K`).
  `matches()` is `\A(?:..)\z` (see `sax::standards_extracting_content_handler`).
- **Java regex `\cX`** is a control char (`X ^ 0x40`), and inside a class it
  consumes the next char — `[^\c\(...]` excludes U+001C, not a backslash.
  Port the *effective* set and leave a comment.
- **`String.compareTo`** is UTF-16 order; Rust `str` order is byte order.
  Identical for BMP-only text; flag it where non-BMP sort order matters.
- **`Locale.ENGLISH` lowercasing** → `str::to_lowercase`.
- **`Double.toString` / `Double.valueOf`** → `java::java_double_to_string`
  (JDK 19+ shortest form: `1.0`, `1.0E7`, `1.0E-4`) and the private
  `java_parse_double` in `metadata::store`. Never `f64`'s `Display`.
- **`String.length()`** counts UTF-16 units → `java::java_len` where Java
  enforces a length limit; **`isBlank`/`Character.isWhitespace`** →
  `java::java_is_blank`/`java_is_whitespace`; **`String.strip()`** → `java::java_strip`; **`Character.isSpaceChar`** (Unicode `Zs`/`Zl`/`Zp`, so U+00A0 but no `	`) → `java::java_is_space_char`.
- **Third-party Java libraries with no Rust equivalent of the same output** (commonmark-java's Markdown renderer) are ported into a crate-private module (`sax::markdown`), trimmed to what Tika calls; tests may check the result with a Rust crate standing in for the library's other half (`pulldown-cmark` for commonmark's HTML renderer, dev-dependency only).
- **`HashMap` iteration order** is unspecified in Java; we use insertion
  order (`IndexMap`) and keep equality/hash order-independent.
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
