// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.cli.TikaCLI` (tika-app): the single-file
//! command line. Every option of the Java CLI is recognised; what needs
//! an unported part of Tika fails with Java's
//! `UnsupportedOperationException` naming it:
//!
//! - Tika Pipes (`-a`, `-z`/`--extract`, `-i`/`-o`, two directories, a
//!   `.json` config as the only argument) and fork mode (`-f`);
//! - `--config` (`TikaLoader`); the built-in defaults are Java's
//!   `tika-config-default-single-file.json`, whose settings only concern
//!   parsers that are not ported yet;
//! - the GUI, `-y` (XMP), `--list-parser-details-adoc`,
//!   `--convert-config-xml-to-json`, `--compare-file-magic`;
//! - network URLs (`file:` URLs and paths work).
//!
//! The parsers are those [`default_parsers`] lists (Java: the
//! `ServiceLoader`); with none ported, every document goes to the
//! `EmptyParser`, which still writes its metadata.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tika_core::config::{EmbeddedLimits, TimeoutLimits};
use tika_core::detect::{
    DefaultDetector, DefaultEncodingDetector, Detector, EncodingDetector,
    tika_core_encoding_detectors,
};
use tika_core::digest::{Algorithm, DigestDef, DigesterFactory};
use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::java::io::{OutputStreamWriter, ReadInputStream, Writer};
use tika_core::java::java_compare;
use tika_core::java::net::JavaUri;
use tika_core::java::xml::{OutputMethod, TransformerHandler};
use tika_core::language::detect::get_language_detectors;
use tika_core::metadata::Metadata;
use tika_core::mime::MediaTypeRegistry;
use tika_core::parser::{
    AutoDetectParser, AutoDetectParserConfig, CompositeParser, DefaultParser, ParseContext, Parser,
    ParserMap, PasswordProvider, RecursiveParserWrapper, SimplePasswordProvider,
    inject_encoding_detector, is_enricher,
};
use tika_core::sax::{
    BasicContentHandlerFactory, BodyContentHandler, DefaultHandler, HandlerType,
    RecursiveParserWrapperHandler, ToMarkdownContentHandler, WriteOutContentHandler,
};
use tika_parser_digest_commons::CommonsDigesterFactory;
use tika_serialization::{JsonMetadata, JsonMetadataList};

/// The parsers Java's `ServiceLoader` would find. Parser crates are added
/// here as they are ported.
pub fn default_parsers() -> Vec<Arc<dyn Parser>> {
    let mut parsers = tika_parser_html::parsers();
    parsers.extend(tika_parser_text::parsers());
    parsers.extend(tika_parser_xml::parsers());
    parsers.extend(tika_parser_pkg::parsers());
    parsers
}

/// The encoding detectors Java's `ServiceLoader` finds on tika-app's class
/// path, in its order (the manifest's `Class-Path`; checked with
/// `tools/registry/EncodingDetectorsProbe.java`): the HTML `<meta>`
/// detector, Mojibuster, the junk filter (the meta detector, which runs
/// last whatever its place), then tika-core's BOM and metadata-charset
/// detectors. When the junk filter abstains, the first base detector with
/// a result wins, so the order matters.
pub fn default_encoding_detectors() -> Vec<Arc<dyn EncodingDetector>> {
    let mut detectors = tika_encoding_detector_html::encoding_detectors();
    detectors.extend(tika_encoding_detector_mojibuster::encoding_detectors());
    detectors.extend(tika_ml_junkdetect::encoding_detectors());
    detectors.extend(tika_core_encoding_detectors());
    detectors
}

/// The detectors Java's `ServiceLoader` finds on tika-app's class path
/// beyond `MimeTypes`, as they are ported: the zip container detector and
/// the gzip specialization detector. `DefaultDetector` orders them by
/// class name.
pub fn default_detectors() -> Vec<Arc<dyn Detector>> {
    let mut detectors = tika_parser_zip_commons::detectors();
    detectors.extend(tika_parser_pkg::detectors());
    detectors
}

fn unsupported(what: &str) -> TikaError {
    TikaError::Runtime {
        class_name: "java.lang.UnsupportedOperationException",
        message: format!("{what} is not ported to tika-rs yet"),
    }
}

fn illegal_argument(message: impl Into<String>) -> TikaError {
    TikaError::Runtime {
        class_name: "java.lang.IllegalArgumentException",
        message: message.into(),
    }
}

fn malformed_url(message: String) -> TikaError {
    TikaError::Runtime {
        class_name: "java.net.MalformedURLException",
        message,
    }
}

/// `Integer.parseInt` / `Long.parseLong`.
fn parse_number<T: std::str::FromStr>(s: &str) -> Result<T, TikaError> {
    s.parse().map_err(|_| TikaError::Runtime {
        class_name: "java.lang.NumberFormatException",
        message: format!("For input string: \"{s}\""),
    })
}

/// `getOutputWriter(output, encoding)`: UTF-8 unless an encoding is given.
fn output_writer<'w>(
    out: &'w mut dyn Write,
    encoding: Option<&str>,
) -> Result<OutputStreamWriter<&'w mut dyn Write>, TikaError> {
    match encoding {
        None => Ok(OutputStreamWriter::utf8(out)),
        Some(e) => OutputStreamWriter::new(out, e).map_err(|_| TikaError::Runtime {
            class_name: "java.io.UnsupportedEncodingException",
            message: e.to_string(),
        }),
    }
}

/// `PrintWriter.println`.
fn println(w: &mut dyn Writer, s: &str) -> Result<(), TikaError> {
    w.write_str(s)?;
    w.write_str("\n")?;
    Ok(())
}

/// The output types (`TikaCLI`'s `OutputType` instances).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OutputType {
    Text,
    TextMain,
    TextAll,
    Metadata,
    Json,
    Xmp,
    Language,
    Detect,
    Markdown,
    Xml,
    Html,
}

/// `java -jar tika-app.jar [option...] [file...]`, writing to `out` and
/// reading `-` from `stdin`.
pub struct TikaCli<'io> {
    out: &'io mut dyn Write,
    stdin: Option<Box<dyn Read + Send>>,
    parsers: Vec<Arc<dyn Parser>>,
    context: ParseContext,
    detector: Option<Arc<DefaultDetector>>,
    parser: Option<Arc<AutoDetectParser>>,
    config_file_path: Option<String>,
    recursive_json: bool,
    encoding: Option<String>,
    password: Option<String>,
    digester_factory: Option<Arc<dyn DigesterFactory>>,
    max_embedded_depth: i32,
    max_embedded_count: i32,
    pipe_mode: bool,
    pretty_print: bool,
    fork_mode: bool,
    task_timeout_millis: Option<i64>,
    progress_timeout_millis: Option<i64>,
    fork_jvm_args: Option<Vec<String>>,
    fork_plugins_dir: Option<String>,
    type_: OutputType,
}

impl std::fmt::Debug for TikaCli<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TikaCli")
            .field("type", &self.type_)
            .finish_non_exhaustive()
    }
}

/// `TikaCLI.main(args)`: `TIKA_PASSWORD` is the default password. With no
/// arguments, standard input is parsed (Java starts the GUI when nothing
/// is waiting on it; the binary decides that).
pub fn main(
    args: &[String],
    out: &mut dyn Write,
    stdin: Box<dyn Read + Send>,
) -> Result<(), TikaError> {
    let mut cli = TikaCli::new(out, stdin);
    if test_for_help(args) {
        return cli.usage();
    }
    if test_for_async(args) {
        return Err(unsupported("Tika Pipes mode (-a, -z, -i/-o, directories)"));
    }
    if args.is_empty() {
        return cli.process("-");
    }
    for arg in args {
        cli.process(arg)?;
    }
    if cli.pipe_mode {
        cli.process("-")?;
    }
    Ok(())
}

fn test_for_help(args: &[String]) -> bool {
    args.iter().any(|s| s == "-?" || s == "--help")
}

fn is_directory(s: &str) -> bool {
    Path::new(s).is_dir()
}

/// `testForAsync`: the arguments Java hands to Tika Pipes.
fn test_for_async(args: &[String]) -> bool {
    if args
        .iter()
        .any(|a| a.starts_with("--convert-config-xml-to-json="))
    {
        return false;
    }
    if args.len() == 1 && !args[0].starts_with('-') && args[0].ends_with(".json") {
        return true;
    }
    if args.len() == 2 && is_directory(&args[0]) {
        return true;
    }
    if args.len() >= 2 {
        let last = &args[args.len() - 1];
        let second_last = &args[args.len() - 2];
        if !last.starts_with('-')
            && !second_last.starts_with('-')
            && is_directory(second_last)
            && (is_directory(last) || !Path::new(last).exists())
        {
            return true;
        }
    }
    args.iter().any(|a| {
        a == "-a"
            || a == "--async"
            || a == "-i"
            || a.starts_with("--input")
            || a == "-o"
            || a.starts_with("--output")
            || a == "-Z"
            || a == "-z"
            || a == "--extract"
            || a.starts_with("--extract-dir")
            || a == "--fileList"
    })
}

/// `new URL(arg)` for an argument that is not a file: a `file:` URL's
/// path; Java's `MalformedURLException` for no or an unknown protocol.
fn url_to_path(arg: &str) -> Result<PathBuf, TikaError> {
    let scheme = arg.split_once(':').map(|(s, _)| s).filter(|s| {
        let mut c = s.chars();
        c.next().is_some_and(|f| f.is_ascii_alphabetic())
            && c.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    });
    let Some(scheme) = scheme else {
        return Err(malformed_url(format!("no protocol: {arg}")));
    };
    match scheme.to_ascii_lowercase().as_str() {
        "file" => {
            let uri = JavaUri::parse(arg)
                .map_err(|_| malformed_url(format!("invalid file URL: {arg}")))?;
            let path = percent_decode(uri.path.as_deref().unwrap_or(""));
            // `/C:/x` names a drive on Windows
            let b = path.as_bytes();
            let path = if cfg!(windows) && b.len() > 2 && b[0] == b'/' && b[2] == b':' {
                path[1..].to_string()
            } else {
                path
            };
            Ok(PathBuf::from(path))
        }
        "http" | "https" | "ftp" | "jar" | "mailto" | "jrt" => {
            Err(unsupported("reading a network URL"))
        }
        other => Err(malformed_url(format!("unknown protocol: {other}"))),
    }
}

/// `%XX` escapes as UTF-8 (`URI.getPath()`).
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Some(v) = std::str::from_utf8(&b[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A composite parser's `getParsers()`: type → parser, rebuilt from its
/// component parsers (a `DefaultParser` leaves enrichers out).
fn parser_map(p: &dyn Parser, context: &ParseContext) -> Option<ParserMap> {
    let mut children = p.component_parsers()?;
    if p.is_default_parser() {
        children.retain(|c| !is_enricher(&**c));
    }
    Some(CompositeParser::with_default_registry(Vec::new()).build_parser_map(&children, context))
}

fn indent(n: usize) -> String {
    " ".repeat(n)
}

impl<'io> TikaCli<'io> {
    pub fn new(out: &'io mut dyn Write, stdin: Box<dyn Read + Send>) -> Self {
        TikaCli {
            out,
            stdin: Some(stdin),
            parsers: default_parsers(),
            context: ParseContext::new(),
            detector: None,
            parser: None,
            config_file_path: None,
            recursive_json: false,
            encoding: None,
            password: std::env::var("TIKA_PASSWORD").ok(),
            digester_factory: None,
            max_embedded_depth: EmbeddedLimits::UNLIMITED,
            max_embedded_count: EmbeddedLimits::UNLIMITED,
            pipe_mode: true,
            pretty_print: false,
            fork_mode: false,
            task_timeout_millis: None,
            progress_timeout_millis: None,
            fork_jvm_args: None,
            fork_plugins_dir: None,
            type_: OutputType::Markdown,
        }
    }

    /// The parsers to load instead of [`default_parsers`].
    pub fn set_parsers(&mut self, parsers: Vec<Arc<dyn Parser>>) {
        self.parsers = parsers;
    }

    fn print(&mut self, s: &str) -> Result<(), TikaError> {
        self.out.write_all(s.as_bytes())?;
        Ok(())
    }

    fn println(&mut self, s: &str) -> Result<(), TikaError> {
        self.print(s)?;
        self.print("\n")
    }

    /// `process(arg)`: one option, or a document to parse.
    pub fn process(&mut self, arg: &str) -> Result<(), TikaError> {
        let value = |prefix: &str| arg[prefix.len()..].to_string();
        match arg {
            "-?" | "--help" => {
                self.pipe_mode = false;
                self.usage()?;
            }
            "-V" | "--version" => {
                self.pipe_mode = false;
                // Java: "Apache Tika <version>" and an empty line
                self.println(&format!("tika-rs {}\n", env!("CARGO_PKG_VERSION")))?;
            }
            "-v" | "--verbose" => log::set_max_level(log::LevelFilter::Debug),
            "-g" | "--gui" => {
                self.pipe_mode = false;
                return Err(unsupported("The GUI"));
            }
            "--list-parser" | "--list-parsers" => {
                self.pipe_mode = false;
                self.display_parsers(false, false)?;
            }
            "--list-parser-names" => {
                self.pipe_mode = false;
                self.display_parser_names()?;
            }
            "--list-detector" | "--list-detectors" => {
                self.pipe_mode = false;
                self.display_detectors()?;
            }
            "--list-detector-names" => {
                self.pipe_mode = false;
                self.display_detector_names()?;
            }
            "--list-parser-detail" | "--list-parser-details" => {
                self.pipe_mode = false;
                self.display_parsers(true, false)?;
            }
            "--list-parser-detail-apt" | "--list-parser-details-apt" => {
                self.pipe_mode = false;
                self.display_parsers(true, true)?;
            }
            "--list-parser-detail-adoc" | "--list-parser-details-adoc" => {
                self.pipe_mode = false;
                return Err(unsupported(
                    "--list-parser-details-adoc (SupportedFormatsAdoc)",
                ));
            }
            "--list-met-models" => {
                self.pipe_mode = false;
                self.display_met_models()?;
            }
            "--list-supported-types" => {
                self.pipe_mode = false;
                self.display_supported_types()?;
            }
            _ if arg.starts_with("--compare-file-magic=") => {
                self.pipe_mode = false;
                return Err(unsupported("--compare-file-magic"));
            }
            _ if arg.starts_with("--convert-config-xml-to-json=") => {
                self.pipe_mode = false;
                return Err(unsupported(
                    "--convert-config-xml-to-json (XmlToJsonConfigConverter)",
                ));
            }
            // ignored: container-aware detectors are always used
            "--container-aware" | "--container-aware-detector" => {}
            _ if arg.starts_with("--config=") => {
                self.config_file_path = Some(value("--config="));
            }
            _ if arg.starts_with("--digest=") => {
                let name = value("--digest=").to_uppercase();
                let algorithm = Algorithm::value_of(&name).ok_or_else(|| {
                    illegal_argument(format!(
                        "No enum constant org.apache.tika.digest.DigestDef.Algorithm.{name}"
                    ))
                })?;
                let mut factory = CommonsDigesterFactory::new();
                factory
                    .set_digests(vec![DigestDef::new(algorithm)])
                    .map_err(|e| TikaError::Runtime {
                        class_name: "java.lang.UnsupportedOperationException",
                        message: e.to_string(),
                    })?;
                self.digester_factory = Some(Arc::new(factory));
            }
            _ if arg.starts_with("--encoding=") => self.encoding = Some(value("--encoding=")),
            _ if arg.starts_with("--password=") => self.password = Some(value("--password=")),
            "-j" | "--json" => self.type_ = OutputType::Json,
            "-J" | "--jsonRecursive" => self.recursive_json = true,
            "-y" | "--xmp" => self.type_ = OutputType::Xmp,
            "-x" | "--xml" => self.type_ = OutputType::Xml,
            "-h" | "--html" => self.type_ = OutputType::Html,
            "--md" => self.type_ = OutputType::Markdown,
            "-t" | "--text" => self.type_ = OutputType::Text,
            "-T" | "--text-main" => self.type_ = OutputType::TextMain,
            "-A" | "--text-all" => self.type_ = OutputType::TextAll,
            "-m" | "--metadata" => self.type_ = OutputType::Metadata,
            "-l" | "--language" => self.type_ = OutputType::Language,
            "-d" | "--detect" => self.type_ = OutputType::Detect,
            "-f" | "--fork" => self.fork_mode = true,
            _ if arg.starts_with("--fork-timeout=") => {
                return Err(illegal_argument(
                    "--fork-timeout was removed in 4.0 because its meaning was ambiguous \
                     (total budget vs. stall detector). Use --task-timeout=<ms> for the total \
                     per-file budget and/or --progress-timeout=<ms> for the stall detector \
                     instead.",
                ));
            }
            _ if arg.starts_with("--task-timeout=") => {
                self.task_timeout_millis = Some(parse_number(&value("--task-timeout="))?);
            }
            _ if arg.starts_with("--progress-timeout=") => {
                self.progress_timeout_millis = Some(parse_number(&value("--progress-timeout="))?);
            }
            _ if arg.starts_with("--fork-jvm-args=") => {
                self.fork_jvm_args = Some(
                    value("--fork-jvm-args=")
                        .split(',')
                        .map(str::to_string)
                        .collect(),
                );
            }
            _ if arg.starts_with("--fork-plugins-dir=") => {
                self.fork_plugins_dir = Some(value("--fork-plugins-dir="));
            }
            _ if arg.starts_with("--maxEmbeddedDepth=") => {
                self.max_embedded_depth = parse_number(&value("--maxEmbeddedDepth="))?;
            }
            _ if arg.starts_with("--maxEmbeddedCount=") => {
                self.max_embedded_count = parse_number(&value("--maxEmbeddedCount="))?;
            }
            "-r" | "--pretty-print" => self.pretty_print = true,
            _ => {
                if arg.starts_with('-') && arg != "-" && !Path::new(arg).exists() {
                    let mut hint = " Run with --help for the full option list.".to_string();
                    if arg.len() > 2 && !arg.starts_with("--") {
                        hint = format!(
                            " Long-form flags require two dashes (try '-{arg}' instead of \
                             '{arg}').{hint}"
                        );
                    }
                    return Err(illegal_argument(format!("Unknown option '{arg}'.{hint}")));
                }
                self.pipe_mode = false;
                self.configure()?;
                self.process_document(arg)?;
            }
        }
        Ok(())
    }

    fn process_document(&mut self, arg: &str) -> Result<(), TikaError> {
        let mut metadata = Metadata::new_instance(Some(&self.context));
        if arg == "-" {
            let stdin = self.stdin.take().unwrap_or_else(|| Box::new(io::empty()));
            let mut tis = TikaInputStream::get(ReadInputStream(stdin));
            if self.fork_mode {
                return Err(unsupported("Fork mode (-f, Tika Pipes)"));
            }
            return self.process_type(&mut tis, &mut metadata);
        }
        let path = if Path::new(arg).is_file() {
            PathBuf::from(arg)
        } else {
            url_to_path(arg)?
        };
        if self.fork_mode {
            return Err(unsupported("Fork mode (-f, Tika Pipes)"));
        }
        let mut tis = TikaInputStream::from_path_with(&path, &mut metadata)?;
        let result = if self.recursive_json {
            self.handle_recursive_json(&mut tis, metadata)
        } else {
            self.process_type(&mut tis, &mut metadata)
        };
        self.out.flush()?;
        result
    }

    /// `configure()`: the parser and detector, and the parse context.
    fn configure(&mut self) -> Result<(), TikaError> {
        if self.config_file_path.is_some() {
            return Err(unsupported("--config (TikaLoader)"));
        }
        log::info!(
            "As a convenience, TikaCLI has turned on several non-default features\nas specified \
             in tika-app/src/main/resources/tika-config-default-single-file.json.\nSee: \
             TIKA-2374, TIKA-4017, TIKA-4354 and TIKA-4472).\nThis is not the default behavior \
             in Tika generally or in tika-server."
        );
        let detector = Arc::new(DefaultDetector::with_detectors(
            None,
            default_detectors(),
            &[],
        ));
        // TikaLoader: the default encoding detectors (EncodingDetectorLoader),
        // then an AutoDetectParser over a CompositeParser over the
        // configured parsers (here the default-parser alone), the encoding
        // detector injected through the tree (ParserLoader.postProcess)
        let encoding_detector: Arc<dyn EncodingDetector> = Arc::new(
            DefaultEncodingDetector::with_detectors(default_encoding_detectors(), &[]),
        );
        let default_parser: Arc<dyn Parser> = Arc::new(DefaultParser::with_encoding_detector(
            None,
            self.parsers.clone(),
            Some(Arc::clone(&encoding_detector)),
            &[],
        ));
        let composite = Arc::new(CompositeParser::with_default_registry(vec![default_parser]));
        inject_encoding_detector(composite.as_ref(), &encoding_detector);
        let parser = Arc::new(AutoDetectParser::build(
            composite,
            Arc::clone(&detector) as Arc<dyn Detector>,
            AutoDetectParserConfig::default(),
        ));
        if let Some(f) = &self.digester_factory {
            self.context
                .set::<Arc<dyn DigesterFactory>>(Some(Arc::clone(f)));
        }
        if self.max_embedded_depth != EmbeddedLimits::UNLIMITED
            || self.max_embedded_count != EmbeddedLimits::UNLIMITED
        {
            self.context.set(Some(self.embedded_limits()));
        }
        // a configured jsoup filter wins over -T's default
        if self.type_ == OutputType::TextMain
            && self
                .context
                .get::<Arc<dyn tika_parser_html::JsoupFilter>>()
                .is_none()
        {
            let filter: Arc<dyn tika_parser_html::JsoupFilter> =
                Arc::new(tika_parser_html::ReadabilityJsoupFilter::new());
            self.context.set(Some(filter));
        }
        self.context
            .set::<Arc<dyn Parser>>(Some(Arc::clone(&parser) as Arc<dyn Parser>));
        let mut password = SimplePasswordProvider::default();
        password.set_password(self.password.clone());
        self.context
            .set::<Arc<dyn PasswordProvider>>(Some(Arc::new(password)));
        self.detector = Some(detector);
        self.parser = Some(parser);
        Ok(())
    }

    fn embedded_limits(&self) -> EmbeddedLimits {
        let mut limits = EmbeddedLimits::default();
        if self.max_embedded_depth != EmbeddedLimits::UNLIMITED {
            limits.set_max_depth(self.max_embedded_depth);
        }
        if self.max_embedded_count != EmbeddedLimits::UNLIMITED {
            limits.set_max_count(self.max_embedded_count);
        }
        limits
    }

    /// `OutputType.process(tis, output, metadata)`.
    fn process_type(
        &mut self,
        tis: &mut TikaInputStream,
        metadata: &mut Metadata,
    ) -> Result<(), TikaError> {
        let parser = Arc::clone(self.parser.as_ref().expect("configured"));
        let encoding = self.encoding.clone();
        let encoding = encoding.as_deref();
        let context = &mut self.context;
        let out: &mut dyn Write = &mut *self.out;
        match self.type_ {
            OutputType::Detect => {
                let detector = self.detector.as_ref().expect("configured");
                let mut writer = output_writer(out, encoding)?;
                let t = detector.detect(Some(tis), metadata, context)?;
                println(&mut writer, &t.to_string())?;
                writer.flush()?;
                Ok(())
            }
            OutputType::Text | OutputType::TextMain => {
                let mut handler = BodyContentHandler::with_writer(output_writer(out, encoding)?);
                parser.parse(tis, &mut handler, metadata, context)
            }
            OutputType::TextAll => {
                let mut handler =
                    WriteOutContentHandler::with_writer(output_writer(out, encoding)?, -1);
                parser.parse(tis, &mut handler, metadata, context)
            }
            OutputType::Metadata | OutputType::Json => {
                // the metadata is written once parse() returns, even after
                // a failure
                let result = parser.parse(tis, &mut DefaultHandler, metadata, context);
                let mut writer = output_writer(out, encoding)?;
                if self.type_ == OutputType::Json {
                    let json = JsonMetadata {
                        pretty_print: self.pretty_print,
                        ..JsonMetadata::new()
                    };
                    writer.write_str(&json.to_json_string(Some(metadata)))?;
                } else {
                    let mut names: Vec<&str> = metadata.names().collect();
                    names.sort_by(|a, b| java_compare(a, b));
                    for name in names {
                        for value in metadata.get_values(name) {
                            println(&mut writer, &format!("{name}: {value}"))?;
                        }
                    }
                }
                writer.flush()?;
                result
            }
            OutputType::Xmp => Err(unsupported("XMP output (-y, tika-xmp)")),
            OutputType::Language => {
                if get_language_detectors(Vec::new()).is_empty() {
                    return Err(TikaError::Runtime {
                        class_name: "java.lang.IllegalStateException",
                        message: "No language detectors available".to_string(),
                    });
                }
                unreachable!("no language detector is ported")
            }
            OutputType::Markdown => {
                let mut markdown =
                    ToMarkdownContentHandler::with_writer(output_writer(out, encoding)?);
                let result = {
                    let mut body = BodyContentHandler::new(&mut markdown);
                    parser.parse(tis, &mut body, metadata, context)
                };
                if let Err(e) = result {
                    // best effort; a failing flush never hides the parse error
                    let _ = markdown.write_partial_content_if_unfinished();
                    return Err(e);
                }
                markdown.write_partial_content_if_unfinished()?;
                Ok(())
            }
            OutputType::Xml | OutputType::Html => {
                let method = if self.type_ == OutputType::Xml {
                    OutputMethod::Xml
                } else {
                    OutputMethod::Html
                };
                let mut handler = TransformerHandler::new(out, method, self.pretty_print, encoding)
                    .map_err(TikaError::from)?;
                // HTML output goes through ExpandedTitleContentHandler
                handler.set_expanded_title(method == OutputMethod::Html);
                parser.parse(tis, &mut handler, metadata, context)
            }
        }
    }

    /// `getContentHandlerFactory(type)`.
    fn content_handler_factory(&self) -> BasicContentHandlerFactory {
        let handler_type = match self.type_ {
            OutputType::Html => HandlerType::Html,
            OutputType::Xml => HandlerType::Xml,
            OutputType::Text => HandlerType::Text,
            OutputType::TextMain => HandlerType::Body,
            OutputType::Markdown => HandlerType::Markdown,
            _ => HandlerType::Ignore,
        };
        BasicContentHandlerFactory::new(handler_type, -1)
    }

    /// `handleRecursiveJson`: what was parsed is written even when the
    /// container fails (the exception is on the first record).
    fn handle_recursive_json(
        &mut self,
        tis: &mut TikaInputStream,
        mut metadata: Metadata,
    ) -> Result<(), TikaError> {
        let parser: Arc<dyn Parser> = Arc::clone(self.parser.as_ref().expect("configured")) as _;
        let wrapper = RecursiveParserWrapper::new(parser);
        let mut handler =
            RecursiveParserWrapperHandler::new(Arc::new(self.content_handler_factory()));
        let result = wrapper.parse(tis, &mut handler, &mut metadata, &mut self.context);
        let list = handler.get_metadata_list();
        if !list.is_empty() {
            // no InferenceDispatcher or metadata filters without a config
            let json = JsonMetadataList {
                pretty_print: self.pretty_print,
                ..JsonMetadataList::new()
            };
            let mut writer = output_writer(&mut *self.out, self.encoding.as_deref())?;
            writer.write_str(&json.to_json_string(Some(&list), self.pretty_print))?;
            writer.flush()?;
        }
        result
    }

    fn display_met_models(&mut self) -> Result<(), TikaError> {
        // Java lists the interfaces `Metadata` implements, leaving out
        // Tika's own: in Tika 4 that is `Serializable` alone, which has no
        // fields
        self.println("Serializable")
    }

    fn display_parsers(&mut self, include_mime_types: bool, apt: bool) -> Result<(), TikaError> {
        self.configure()?;
        let parser: Arc<dyn Parser> = Arc::clone(self.parser.as_ref().expect("configured")) as _;
        self.display_parser(&parser, include_mime_types, apt, 3)
    }

    fn display_parser(
        &mut self,
        p: &Arc<dyn Parser>,
        include_mime_types: bool,
        apt: bool,
        i: usize,
    ) -> Result<(), TikaError> {
        let mut decorated = None;
        let mut p = Arc::clone(p);
        if let Some(inner) = p.wrapped_parser() {
            decorated = Some(format!(
                " (Wrapped by {})",
                p.decoration_name().unwrap_or_default()
            ));
            p = inner;
        }
        let is_composite = p.component_parsers().is_some();
        let class = p.class_name();
        let name = if apt {
            let dot = class.rfind('.').map_or(0, |d| d + 1);
            format!(
                "{}{{{{{{./api/{}}}{}}}}}",
                &class[..dot],
                class.replace('.', "/"),
                &class[dot..]
            )
        } else {
            format!("{class}{}", decorated.unwrap_or_default())
        };
        if !apt || !is_composite {
            let line = format!(
                "{}{}{}{}",
                indent(i),
                if apt { "* " } else { "" },
                name,
                if is_composite {
                    " (Composite Parser):"
                } else {
                    ""
                }
            );
            self.println(&line)?;
            if apt {
                self.println("")?;
            }
            if include_mime_types && !is_composite {
                for mt in p.get_supported_types(&self.context) {
                    let line = format!("{}{}{mt}", indent(i + 3), if apt { "* " } else { "" });
                    self.println(&line)?;
                    if apt {
                        self.println("")?;
                    }
                }
            }
        }
        if is_composite {
            let map = parser_map(&*p, &self.context).unwrap_or_default();
            for sp in sort_parsers(&map) {
                self.display_parser(&sp, include_mime_types, apt, i + if apt { 0 } else { 3 })?;
            }
        }
        Ok(())
    }

    fn display_detectors(&mut self) -> Result<(), TikaError> {
        self.configure()?;
        let detector = Arc::clone(self.detector.as_ref().expect("configured"));
        self.println("org.apache.tika.detect.DefaultDetector (Composite Detector):")?;
        for d in detector.get_detectors() {
            self.println(&format!("{}{}", indent(2), d.class_name()))?;
        }
        Ok(())
    }

    fn display_parser_names(&mut self) -> Result<(), TikaError> {
        self.configure()?;
        let parser: Arc<dyn Parser> = Arc::clone(self.parser.as_ref().expect("configured")) as _;
        let mut seen = Vec::new();
        collect_parser_classes(&parser, &self.context, &mut seen);
        self.print_names(seen)
    }

    fn display_detector_names(&mut self) -> Result<(), TikaError> {
        self.configure()?;
        let detector = Arc::clone(self.detector.as_ref().expect("configured"));
        let mut seen: Vec<&'static str> = Vec::new();
        for d in detector.get_detectors() {
            if !seen.contains(&d.class_name()) {
                seen.push(d.class_name());
            }
        }
        self.print_names(seen)
    }

    /// `printNames`: the friendly names come from the component registry
    /// (`TikaLoader`), which is not ported.
    fn print_names(&mut self, mut classes: Vec<&'static str>) -> Result<(), TikaError> {
        classes.sort_by(|a, b| java_compare(a, b));
        for class in classes {
            self.println(&format!("{class}\t(not registered)"))?;
        }
        Ok(())
    }

    /// `displaySupportedTypes`: every known type, its aliases and
    /// supertype, and the parser a fresh `AutoDetectParser` picks for it.
    fn display_supported_types(&mut self) -> Result<(), TikaError> {
        let default_parser: Arc<dyn Parser> =
            Arc::new(DefaultParser::with_parsers(None, self.parsers.clone(), &[]));
        let parser = AutoDetectParser::with_parsers(vec![default_parser]);
        let context = ParseContext::new();
        let registry = MediaTypeRegistry::get_default_registry();
        let parsers = parser.as_composite().get_parsers(&context);
        let mut lines = Vec::new();
        for type_ in registry.types() {
            lines.push(type_.to_string());
            for alias in registry.aliases(&type_) {
                lines.push(format!("  alias:     {alias}"));
            }
            if let Some(supertype) = registry.supertype(&type_) {
                lines.push(format!("  supertype: {supertype}"));
            }
            if let Some(p) = parsers.get(&type_) {
                let p = match parser_map(&**p, &context) {
                    Some(map) => map.get(&type_).cloned(),
                    None => Some(Arc::clone(p)),
                };
                if let Some(p) = p {
                    lines.push(format!("  parser:    {}", p.class_name()));
                }
            }
        }
        drop(registry);
        for line in lines {
            self.println(&line)?;
        }
        Ok(())
    }

    fn usage(&mut self) -> Result<(), TikaError> {
        let text = usage_text();
        self.print(&text)
    }
}

/// `sortParsers(invertMediaTypeMap(map))`: each parser once, by class name.
fn sort_parsers(map: &ParserMap) -> Vec<Arc<dyn Parser>> {
    let mut parsers: Vec<Arc<dyn Parser>> = Vec::new();
    for p in map.values() {
        if !parsers.iter().any(|q| Arc::ptr_eq(q, p)) {
            parsers.push(Arc::clone(p));
        }
    }
    parsers.sort_by(|a, b| java_compare(a.class_name(), b.class_name()));
    parsers
}

/// `collectParserClasses`: the leaf parsers' classes, first seen first.
fn collect_parser_classes(
    p: &Arc<dyn Parser>,
    context: &ParseContext,
    out: &mut Vec<&'static str>,
) {
    let p = p.wrapped_parser().unwrap_or_else(|| Arc::clone(p));
    match parser_map(&*p, context) {
        Some(map) => {
            for sub in map.values() {
                collect_parser_classes(sub, context, out);
            }
        }
        None => {
            if !out.contains(&p.class_name()) {
                out.push(p.class_name());
            }
        }
    }
}

/// `usage()`. The program is `tika-rs`.
fn usage_text() -> String {
    let lines: Vec<String> = vec![
        "usage: tika-rs [option...] [file...]".into(),
        "".into(),
        "Options:".into(),
        "    -?  or --help          Print this usage message".into(),
        "    -v  or --verbose       Print debug level messages".into(),
        "    -V  or --version       Print the Apache Tika version number".into(),
        "".into(),
        "    -g  or --gui           Start the Apache Tika GUI".into(),
        "".into(),
        "    --config=<tika-config.json>".into(),
        "        TikaConfig file (JSON as of Tika 4.x). Must be specified before -g or -f !".into(),
        "    --convert-config-xml-to-json=<input.xml>".into(),
        "        Convert a legacy 3.x XML config to 4.x JSON format (parsers section only),".into(),
        "        writing the JSON to stdout. Redirect to save, e.g.:".into(),
        "        --convert-config-xml-to-json=tika-config.xml > tika-config.json".into(),
        "".into(),
        "    -x  or --xml           Output XHTML content".into(),
        "    -h  or --html          Output HTML content".into(),
        "    -t  or --text          Output plain text content (body)".into(),
        "    --md                   Output Markdown content (body) (default)".into(),
        "    -T  or --text-main     Output plain text content (HTML: main content only, via Readability)".into(),
        "    -A  or --text-all      Output all text content".into(),
        "    -m  or --metadata      Output only metadata".into(),
        "    -j  or --json          Output metadata in JSON".into(),
        "    -y  or --xmp           Output metadata in XMP".into(),
        "    -J  or --jsonRecursive Output metadata and content from all".into(),
        "                           embedded files (choose content type".into(),
        "                           with -x, -h, -t or -m; default is --md)".into(),
        "    -a  or --async         Run Tika in async mode: -a -c <tika-config.json> [-p <pluginsDir>]".into(),
        "    -l  or --language      Output only language".into(),
        "    -d  or --detect        Detect document type".into(),
        "           --digest=X      Include digest X (md2, md5, sha1,".into(),
        "                               sha256, sha384, sha512)".into(),
        "    --encoding=X           Use output encoding X".into(),
        "    --password=X           Use document password X".into(),
        "    -z  or --extract       Extract attachments (a single file: into <input>-unpacked/)".into(),
        "    --extract-dir=<dir>    Specify target directory for -z".into(),
        "    --maxEmbeddedDepth=X   Maximum depth for embedded document extraction".into(),
        "    --maxEmbeddedCount=X   Maximum number of embedded documents to extract".into(),
        "    -r  or --pretty-print  For JSON, XML and XHTML outputs, adds newlines and".into(),
        "                           whitespace, for better readability".into(),
        "".into(),
        "Fork Mode (process isolation):".into(),
        "    -f  or --fork          Run parsing in a forked JVM process for isolation".into(),
        "                           Protects against parser crashes, OOM, and timeouts".into(),
        "    --task-timeout=<ms>    Total per-file budget in milliseconds".into(),
        format!(
            "                           (default: {})",
            TimeoutLimits::DEFAULT_TOTAL_TASK_TIMEOUT_MILLIS
        ),
        "    --progress-timeout=<ms> Stall detector: max time with no progress".into(),
        format!(
            "                           (default: {})",
            TimeoutLimits::DEFAULT_PROGRESS_TIMEOUT_MILLIS
        ),
        "    --fork-jvm-args=<args> JVM args for forked process (comma-separated)".into(),
        "                           e.g., --fork-jvm-args=-Xmx512m,-Dsome.prop=value".into(),
        "    --fork-plugins-dir=<dir> Directory containing plugin zips".into(),
        "".into(),
        "    --list-parsers".into(),
        "         List the available document parsers".into(),
        "    --list-parser-names".into(),
        "         List parsers as tab-separated class-name<TAB>friendly-name".into(),
        "         (friendly names are the kebab-case keys used in JSON config)".into(),
        "    --list-parser-details".into(),
        "         List the available document parsers and their supported mime types".into(),
        "    --list-parser-details-apt".into(),
        "         List the available document parsers and their supported mime types in apt format.".into(),
        "    --list-parser-details-adoc".into(),
        "         Same, in AsciiDoc; regenerates docs/modules/ROOT/partials/supported-formats.adoc".into(),
        "    --list-detectors".into(),
        "         List the available document detectors".into(),
        "    --list-detector-names".into(),
        "         List detectors as tab-separated class-name<TAB>friendly-name".into(),
        "    --list-met-models".into(),
        "         List the available metadata models, and their supported keys".into(),
        "    --list-supported-types".into(),
        "         List all known media types and related information".into(),
        "".into(),
        "".into(),
        "    --compare-file-magic=<dir>".into(),
        "         Compares Tika's known media types to the File(1) tool's magic directory".into(),
        "Description:".into(),
        "    Apache Tika will parse the file(s) specified on the".into(),
        "    command line and output the extracted text content".into(),
        "    or metadata to standard output.".into(),
        "".into(),
        "    Instead of a file name you can also specify the URL".into(),
        "    of a document to be parsed.".into(),
        "".into(),
        "    If no file name or URL is specified (or the special".into(),
        "    name \"-\" is used), then the standard input stream".into(),
        "    is parsed. If no arguments were given and no input".into(),
        "    data is available, the GUI is started instead.".into(),
        "".into(),
        "- GUI mode".into(),
        "".into(),
        "    Use the \"--gui\" (or \"-g\") option to start the".into(),
        "    Apache Tika GUI. You can drag and drop files from".into(),
        "    a normal file explorer to the GUI window to extract".into(),
        "    text content and metadata from the files.".into(),
        "".into(),
        "- Tika Pipes mode".into(),
        "".into(),
        "    For processing many documents from a directory, S3, GCS, Azure, JDBC, etc.".into(),
        "    Simplest invocation is two directories as args with no other args:".into(),
        "         tika-rs <inputDirectory> <outputDirectory>".into(),
        "".into(),
        "Tika Pipes Options:".into(),
        "    -i, --inputDir=<dir>       Input directory".into(),
        "    -o, --outputDir=<dir>      Output directory".into(),
        "    -n, --numClients           Number of forked processes".into(),
        "    --Xmx=<size>               -Xmx for the forked processes, e.g. --Xmx=1g".into(),
        "    -T, --timeoutMillis        Timeout for each parse in milliseconds".into(),
        "    -c, --config=<file>        Tika config file (--config=<file> also accepted)".into(),
        "    -p, --pluginsDir           Plugins directory".into(),
        "    --fileList                 File list (one path per line, relative to --inputDir or absolute)".into(),
        "    --handler                  Handler type: t=text, h=html, x=xml, m=markdown, b=body, i=ignore (default: m)".into(),
        "    --concatenate              Concatenate content from all embedded documents".into(),
        "    --content-only             Output only extracted content (no JSON wrapper); implies --concatenate".into(),
        "    --on-exists                Behavior when an output file exists: exception (default), replace, skip".into(),
        "    -Z                         Recursively unpack all the attachments, too".into(),
        "    --unpack-format=<format>   Output format: FRICTIONLESS (default) or REGULAR".into(),
        "    --unpack-mode=<mode>       Output mode: DIRECTORY (default: loose files) or ZIPPED".into(),
        "    --unpack-include-metadata  Metadata for every extracted file. A Frictionless package".into(),
        "                               carries rmeta.json by default; this adds per-file".into(),
        "                               sidecars to REGULAR zip output".into(),
        "".into(),
        "".into(),
    ];
    let mut s = lines.join("\n");
    s.push('\n');
    s
}
