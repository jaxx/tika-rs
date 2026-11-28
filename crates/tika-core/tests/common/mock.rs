// SPDX-License-Identifier: Apache-2.0

//! Port of the test `org.apache.tika.parser.mock.MockParser`, and the
//! `TikaTest` helpers that drive it (`getRecursiveMetadata`, `getXML`,
//! `assertContainsCount`).
//!
//! The mock reads an XML script (`<mock>` with one action per child
//! element) into a small DOM and performs the actions. Java's thread
//! interrupts are emulated by a per-thread flag ([`ThreadFlags`]) that the
//! mock's sleeps poll.

use std::cell::{OnceCell, RefCell};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use quick_xml::XmlVersion;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::Event;
use tika_core::config::ParseTimeout;
use tika_core::detect::DefaultDetector;
use tika_core::error::{JavaRuntimeException, TikaError};
use tika_core::extractor::embedded_document_util::get_embedded_document_extractor;
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties};
use tika_core::mime::{MediaType, MimeTypes, MimeTypesFactory, TIKA_MIMETYPES_XML};
use tika_core::parser::{
    AutoDetectParser, AutoDetectParserConfig, DefaultParser, ParseContext, ParseRecord, Parser,
    RecursiveParserWrapper,
};
use tika_core::sax::{
    BasicContentHandlerFactory, ContentHandler, EmbeddedContentHandler, HandlerType,
    RecursiveParserWrapperHandler, StrictXhtmlValidator, ToXmlContentHandler, XhtmlContentHandler,
};

use super::JavaRandom;

// ---- a minimal DOM ----

/// A DOM node: an element or text (character data and CDATA).
#[derive(Debug, Clone)]
pub enum Node {
    Element(Element),
    Text(String),
}

#[derive(Debug, Clone, Default)]
pub struct Element {
    pub name: String,
    pub attributes: Vec<(String, String)>,
    pub children: Vec<Node>,
}

impl Element {
    /// `getAttributes().getNamedItem(name).getNodeValue()`.
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// `getTextContent()`: the text of every descendant, in order.
    pub fn text_content(&self) -> String {
        let mut s = String::new();
        self.collect_text(&mut s);
        s
    }

    fn collect_text(&self, s: &mut String) {
        for child in &self.children {
            match child {
                Node::Text(t) => s.push_str(t),
                Node::Element(e) => e.collect_text(s),
            }
        }
    }
}

/// `DocumentBuilder.parse`: the document element. Comments, processing
/// instructions and the declaration are dropped (Java keeps comment nodes,
/// which the mock skips as non-elements).
pub fn parse_dom(bytes: &[u8]) -> Result<Element, String> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    let mut reader = quick_xml::Reader::from_str(text);
    let config = reader.config_mut();
    config.expand_empty_elements = true;
    config.check_end_names = true;
    let mut stack: Vec<Element> = Vec::new();
    let mut root = None;
    let push_text = |stack: &mut Vec<Element>, t: String| {
        if let Some(top) = stack.last_mut() {
            top.children.push(Node::Text(t));
        }
    };
    loop {
        match reader.read_event().map_err(|e| e.to_string())? {
            Event::Start(e) => {
                let mut element = Element {
                    name: <str as ToOwned>::to_owned(e.name().as_ref()),
                    ..Default::default()
                };
                for a in e.attributes() {
                    let a = a.map_err(|e| e.to_string())?;
                    let value = a
                        .normalized_value(XmlVersion::Implicit1_0)
                        .map_err(|e| e.to_string())?;
                    element.attributes.push((
                        <str as ToOwned>::to_owned(a.key.as_ref()),
                        value.into_owned(),
                    ));
                }
                stack.push(element);
            }
            Event::End(_) => {
                let done = stack.pop().ok_or("unbalanced end tag")?;
                match stack.last_mut() {
                    Some(parent) => parent.children.push(Node::Element(done)),
                    None => root = Some(done),
                }
            }
            Event::Text(t) => push_text(&mut stack, t.xml10_content().into_owned()),
            Event::CData(c) => push_text(&mut stack, c.xml10_content().into_owned()),
            Event::GeneralRef(r) => {
                let resolved = match r.resolve_char_ref().map_err(|e| e.to_string())? {
                    Some(c) => c.to_string(),
                    None => {
                        let name = r.xml10_content();
                        resolve_predefined_entity(&name)
                            .ok_or_else(|| format!("undeclared entity {name}"))?
                            .to_string()
                    }
                };
                push_text(&mut stack, resolved);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    root.ok_or_else(|| "no document element".to_string())
}

// ---- emulated thread interrupts ----

/// Java's per-thread interrupt status, plus whether the thread is in one
/// of the mock's sleeps (Java: `Thread.State.TIMED_WAITING`).
#[derive(Debug, Default)]
pub struct ThreadFlags {
    interrupted: AtomicBool,
    sleeping: AtomicBool,
}

impl ThreadFlags {
    /// `Thread.interrupt()`.
    pub fn interrupt(&self) {
        self.interrupted.store(true, Ordering::SeqCst);
    }

    pub fn is_sleeping(&self) -> bool {
        self.sleeping.load(Ordering::SeqCst)
    }
}

thread_local! {
    static FLAGS: RefCell<Arc<ThreadFlags>> = RefCell::new(Arc::new(ThreadFlags::default()));
}

/// The current thread's flags (Java: `Thread.currentThread()`).
pub fn current_thread_flags() -> Arc<ThreadFlags> {
    FLAGS.with(|f| Arc::clone(&f.borrow()))
}

/// `Thread.currentThread().isInterrupted()`.
fn is_interrupted() -> bool {
    current_thread_flags().interrupted.load(Ordering::SeqCst)
}

/// `Thread.sleep(millis)`: `Err` (Java: `InterruptedException`, which
/// clears the status) when the thread is interrupted while sleeping.
fn sleep(millis: u64) -> Result<(), ()> {
    let flags = current_thread_flags();
    let deadline = Instant::now() + Duration::from_millis(millis);
    flags.sleeping.store(true, Ordering::SeqCst);
    let result = loop {
        if flags.interrupted.swap(false, Ordering::SeqCst) {
            break Err(());
        }
        let now = Instant::now();
        if now >= deadline {
            break Ok(());
        }
        std::thread::sleep((deadline - now).min(Duration::from_millis(5)));
    };
    flags.sleeping.store(false, Ordering::SeqCst);
    result
}

// ---- the parser ----

static TIMES_INITIATED: AtomicUsize = AtomicUsize::new(0);

/// The `java.lang` unchecked classes a `<throw>` can name (they become a
/// panic, which `CompositeParser` catches as a `RuntimeException`).
const RUNTIME_CLASSES: &[&str] = &[
    "java.lang.RuntimeException",
    "java.lang.NullPointerException",
    "java.lang.IllegalArgumentException",
    "java.lang.IllegalStateException",
    "java.lang.UnsupportedOperationException",
    "java.lang.ArrayIndexOutOfBoundsException",
    "java.lang.IndexOutOfBoundsException",
    "java.lang.ClassCastException",
    "java.lang.ArithmeticException",
    "java.lang.OutOfMemoryError",
    "java.lang.StackOverflowError",
    "java.lang.AssertionError",
];

fn throw_runtime(class_name: &'static str, message: impl Into<String>) -> ! {
    std::panic::panic_any(JavaRuntimeException {
        class_name,
        message: message.into(),
    })
}

/// The mock's `XHTMLContentHandler`. The actions write the metadata the
/// handler would hold, so it is made (and `startDocument` sent) just
/// before the first action that writes, over a copy of the metadata as it
/// is then: Java's handler reads the live object at the first body event,
/// and the actions before it send no SAX events, so downstream sees the
/// same events and head.
struct LazyXhtml<'a, 'm> {
    handler: Option<&'a mut dyn ContentHandler>,
    head: &'m OnceCell<Metadata>,
    xhtml: Option<XhtmlContentHandler<'a, 'm>>,
}

impl<'a, 'm> LazyXhtml<'a, 'm> {
    fn get(&mut self, metadata: &Metadata) -> Result<&mut XhtmlContentHandler<'a, 'm>, TikaError> {
        if self.xhtml.is_none() {
            let head = self.head.get_or_init(|| metadata.clone());
            let mut xhtml = XhtmlContentHandler::new(self.handler.take().unwrap(), head);
            xhtml.start_document()?;
            self.xhtml = Some(xhtml);
        }
        Ok(self.xhtml.as_mut().unwrap())
    }
}

/// `MockParser`: performs the actions of an `application/mock+xml` script.
pub struct MockParser {
    random: Mutex<JavaRandom>,
}

impl Default for MockParser {
    fn default() -> Self {
        Self::new()
    }
}

impl MockParser {
    pub fn new() -> Self {
        TIMES_INITIATED.fetch_add(1, Ordering::SeqCst);
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos() as i64;
        MockParser {
            random: Mutex::new(JavaRandom::new(seed)),
        }
    }

    pub fn reset_times_initiated() {
        TIMES_INITIATED.store(0, Ordering::SeqCst);
    }

    pub fn get_times_initiated() -> usize {
        TIMES_INITIATED.load(Ordering::SeqCst)
    }

    fn execute_action(
        &self,
        action: &Element,
        metadata: &mut Metadata,
        context: &mut ParseContext,
        xhtml: &mut LazyXhtml<'_, '_>,
    ) -> Result<(), TikaError> {
        match action.name.as_str() {
            "metadata" => metadata_action(action, metadata),
            "parentMetadata" => {
                let mut to_transmit = Metadata::new();
                metadata_action(action, &mut to_transmit);
                context
                    .get::<ParseRecord>()
                    .expect("a ParseRecord (NullPointerException in Java)")
                    .add_metadata(to_transmit);
            }
            "write" => write(action, xhtml.get(metadata)?)?,
            "throw" => throw_it(action)?,
            "hang" => hang(action),
            "fakeload" => fakeload(action),
            "checkpointedSleep" => checkpointed_sleep(action, context),
            "oom" => throw_runtime("java.lang.OutOfMemoryError", "Java heap space"),
            "print_out" | "print_err" => self.print(action)?,
            "embedded" => handle_embedded(action, xhtml.get(metadata)?, context)?,
            "throwIllegalChars" => {
                return Err(
                    io::Error::other("Can't say \u{0} in xml or \u{1} or \u{2} or \u{3}").into(),
                );
            }
            "system_exit" => std::process::exit(1),
            "thread_interrupt" => current_thread_flags().interrupt(),
            other => throw_runtime(
                "java.lang.IllegalArgumentException",
                format!("Didn't recognize mock action: {other}"),
            ),
        }
        Ok(())
    }

    /// `print`: `static` (the original streams) and not are the same here:
    /// Rust has no `System.setOut`.
    fn print(&self, action: &Element) -> io::Result<()> {
        let bytes = match action.attr("random") {
            Some(n) => {
                let mut b = vec![0u8; n.parse::<usize>().unwrap()];
                self.random.lock().unwrap().next_bytes(&mut b);
                b
            }
            None => action.text_content().into_bytes(),
        };
        if action.name == "print_out" {
            io::stdout().write_all(&bytes)
        } else {
            io::stderr().write_all(&bytes)
        }
    }
}

fn metadata_action(action: &Element, metadata: &mut Metadata) {
    // Java throws a NullPointerException unless there is a name
    let name = action
        .attr("name")
        .unwrap_or_else(|| throw_runtime("java.lang.NullPointerException", ""));
    let value = action.text_content();
    if action.attr("action") == Some("set") {
        metadata.set_str(name, value.as_str());
    } else {
        metadata.add_str(name, value.as_str());
    }
}

fn write(action: &Element, xhtml: &mut XhtmlContentHandler<'_, '_>) -> Result<(), TikaError> {
    let element = action.attr("element").unwrap_or("p");
    let times: i32 = action.attr("times").map_or(1, |t| t.parse().unwrap());
    let text = action.text_content();
    for _ in 0..times {
        xhtml.start_element_named(element)?;
        xhtml.characters(&text)?;
        xhtml.end_element_named(element)?;
    }
    Ok(())
}

/// `throwIt(className, msg)`: the Java class becomes its `TikaError`
/// (checked ones) or a panic carrying the class (unchecked ones).
fn throw_it(action: &Element) -> Result<(), TikaError> {
    let class_name = action.attr("class").unwrap();
    let msg = action.text_content();
    Err(match class_name {
        "java.io.IOException" => io::Error::other(msg).into(),
        "org.xml.sax.SAXException" => TikaError::sax(msg),
        "org.apache.tika.exception.TikaException" => TikaError::tika(msg),
        "org.apache.tika.exception.EncryptedDocumentException" => {
            TikaError::encrypted_document_msg(msg)
        }
        "org.apache.tika.exception.AccessPermissionException" => {
            TikaError::access_permission_msg(msg)
        }
        "org.apache.tika.exception.UnsupportedFormatException" => {
            TikaError::unsupported_format(msg)
        }
        "org.apache.tika.exception.CorruptedFileException" => TikaError::corrupted_file(msg),
        "org.apache.tika.exception.ZeroByteFileException" => TikaError::zero_byte_file(msg),
        other => match RUNTIME_CLASSES.iter().find(|c| **c == other) {
            Some(c) => throw_runtime(c, msg),
            None => throw_runtime(
                "java.lang.RuntimeException",
                format!("couldn't create throwable class:{other}"),
            ),
        },
    })
}

fn hang(action: &Element) {
    let interruptible = action.attr("interruptible").is_none_or(|v| v == "true");
    let heavy = action.attr("heavy") == Some("true");
    let millis: u64 = action
        .attr("millis")
        .unwrap_or_else(|| {
            throw_runtime(
                "java.lang.RuntimeException",
                "Must specify \"millis\" attribute for hang.",
            )
        })
        .parse()
        .unwrap_or_else(|_| {
            throw_runtime(
                "java.lang.RuntimeException",
                "Value for \"millis\" attribute must be a long.",
            )
        });
    if heavy {
        let pulse: u64 = action
            .attr("pulse_millis")
            .unwrap_or_else(|| {
                throw_runtime(
                    "java.lang.RuntimeException",
                    "Must specify attribute \"pulse_millis\" if the hang is \"heavy\"",
                )
            })
            .parse()
            .unwrap_or_else(|_| {
                throw_runtime(
                    "java.lang.RuntimeException",
                    "Value for \"pulse_millis\" attribute must be a long.",
                )
            });
        hang_heavy(millis, pulse, interruptible);
    } else {
        sleep_for(millis, interruptible);
    }
}

/// `hangHeavy`: busy work, checking every `pulse` millis for the deadline
/// or (when interruptible) an interrupt.
fn hang_heavy(max_millis: u64, pulse: u64, interruptible: bool) {
    let start = Instant::now();
    let mut last_checked = start;
    let mut x = 1.0f64;
    loop {
        x = std::hint::black_box(x / 1.000_001 + 1.0);
        if last_checked.elapsed() > Duration::from_millis(pulse) {
            last_checked = Instant::now();
            if interruptible && is_interrupted() {
                return;
            }
            if start.elapsed() > Duration::from_millis(max_millis) {
                return;
            }
        }
    }
}

/// `sleep(maxMillis, isInterruptible)`.
fn sleep_for(max_millis: u64, interruptible: bool) {
    let start = Instant::now();
    let mut remaining = max_millis;
    loop {
        if sleep(remaining).is_err() && interruptible {
            return;
        }
        let elapsed = start.elapsed().as_millis() as u64;
        if elapsed >= max_millis {
            break;
        }
        remaining = max_millis - elapsed;
    }
}

/// `fakeload`: `numThreads` threads (default 1) keep a CPU busy and hold
/// `mb` megabytes for `millis`. (Java's fakeload library targets the `cpu`
/// percentage; here the load is a duty cycle of it.)
fn fakeload(action: &Element) {
    let (Some(millis), Some(cpu), Some(mb)) =
        (action.attr("millis"), action.attr("cpu"), action.attr("mb"))
    else {
        throw_runtime(
            "java.lang.IllegalArgumentException",
            "must specify 'millis' (time to process), 'cpu' (% cpu as an integer, e.g. 50% \
             would be '50'), and 'mb' (megabytes as an integer)",
        )
    };
    let millis: u64 = millis.parse().unwrap();
    let cpu: u64 = cpu.parse::<u64>().unwrap().min(100);
    let mb: usize = mb.parse().unwrap();
    let threads: usize = action.attr("numThreads").map_or(1, |n| n.parse().unwrap());
    let handles: Vec<_> = (0..threads)
        .map(|_| {
            std::thread::spawn(move || {
                let held = vec![1u8; mb * 1024 * 1024];
                let start = Instant::now();
                while start.elapsed() < Duration::from_millis(millis) {
                    let busy = Instant::now();
                    while busy.elapsed() < Duration::from_millis(cpu / 10) {
                        std::hint::black_box(&held);
                    }
                    std::thread::sleep(Duration::from_millis((100 - cpu) / 10));
                }
                std::hint::black_box(held.len())
            })
        })
        .collect();
    for h in handles {
        let _ = h.join();
    }
}

/// `checkpointedSleep`: sleeps `millis`, checkpointing the parse timeout
/// every `intervalMillis`.
fn checkpointed_sleep(action: &Element, context: &ParseContext) {
    let millis: u64 = action.attr("millis").unwrap().parse().unwrap();
    let interval: u64 = action.attr("intervalMillis").unwrap().parse().unwrap();
    let deadline = Instant::now() + Duration::from_millis(millis);
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        if remaining.is_zero() {
            break;
        }
        if sleep(interval.min(remaining.as_millis() as u64)).is_err() {
            // Java re-sets the interrupt status and returns
            current_thread_flags().interrupt();
            return;
        }
        ParseTimeout::checkpoint_context(Some(context));
    }
}

fn handle_embedded(
    action: &Element,
    xhtml: &mut XhtmlContentHandler<'_, '_>,
    context: &mut ParseContext,
) -> Result<(), TikaError> {
    let file_name = action.attr("filename").unwrap_or("");
    let content_type = action.attr("content-type").unwrap_or("");
    let embedded_text = action.text_content();
    let extractor = get_embedded_document_extractor(context);
    let mut m = Metadata::new();
    m.set(&tika_core_properties::RESOURCE_NAME_KEY, file_name);
    if !content_type.is_empty() {
        m.set(&http_headers::CONTENT_TYPE, content_type);
    }
    // respects EmbeddedLimits
    if !extractor.should_parse_embedded(&m, context)? {
        return Ok(());
    }
    let mut tis = TikaInputStream::from_bytes(embedded_text.into_bytes());
    extractor.parse_embedded(
        &mut tis,
        &mut EmbeddedContentHandler::new(&mut *xhtml),
        &mut m,
        context,
        true,
    )
}

impl Parser for MockParser {
    fn get_supported_types(
        &self,
        _context: &ParseContext,
    ) -> std::collections::BTreeSet<MediaType> {
        std::collections::BTreeSet::from([MediaType::application("mock+xml").unwrap()])
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        if is_interrupted() {
            return Err(TikaError::tika("interrupted").with_source(io::Error::new(
                io::ErrorKind::Interrupted,
                "InterruptedException",
            )));
        }
        let mut bytes = Vec::new();
        tis.read_to_end(&mut bytes)?;
        // a SAX failure on read is an IOException, to tell it from one
        // while writing
        let root = parse_dom(&bytes).map_err(io::Error::other)?;
        let actions: Vec<&Element> = root
            .children
            .iter()
            .filter_map(|n| match n {
                Node::Element(e) => Some(e),
                Node::Text(_) => None,
            })
            .collect();
        let head = OnceCell::new();
        let mut xhtml = LazyXhtml {
            handler: Some(handler),
            head: &head,
            xhtml: None,
        };
        for action in actions {
            if let Err(e) = self.execute_action(action, metadata, context, &mut xhtml) {
                // Java's startDocument came before the failing action
                xhtml.get(metadata)?;
                return Err(e);
            }
        }
        xhtml.get(metadata)?.end_document()?;
        Ok(())
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.mock.MockParser"
    }
}

// ---- TikaTest ----

/// The test class path's types: the default ones plus
/// `custom-mimetypes.xml` (which declares `application/mock+xml`).
pub static TEST_MIME_TYPES: LazyLock<Arc<MimeTypes>> = LazyLock::new(|| {
    let custom = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mime/custom-mimetypes.xml"),
    )
    .unwrap();
    Arc::new(MimeTypesFactory::create_from([TIKA_MIMETYPES_XML.as_bytes(), &custom]).unwrap())
});

/// `TikaTest.AUTO_DETECT_PARSER`: `new AutoDetectParser()` on the test
/// class path, where the `ServiceLoader` finds the `MockParser`.
pub fn auto_detect_parser() -> Arc<AutoDetectParser> {
    let registry = (*TEST_MIME_TYPES.get_media_type_registry()).clone();
    let default_parser = DefaultParser::with_parsers(
        Some(registry.clone()),
        vec![Arc::new(MockParser::new())],
        &[],
    );
    Arc::new(AutoDetectParser::with_config(
        registry,
        Arc::new(default_parser),
        None,
        Arc::new(DefaultDetector::with_mime_types(Arc::clone(
            &TEST_MIME_TYPES,
        ))),
        AutoDetectParserConfig::default(),
    ))
}

/// `/test-documents/<name>`.
pub fn test_document(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/test-documents")
        .join(name)
}

fn validating_factory(type_: HandlerType) -> Arc<BasicContentHandlerFactory> {
    let mut f = BasicContentHandlerFactory::new(type_, -1);
    f.set_validate_xhtml(true);
    Arc::new(f)
}

/// `getRecursiveMetadata(tis, parser, metadata, context, suppressException)`.
pub fn get_recursive_metadata_with(
    tis: &mut TikaInputStream,
    parser: Arc<dyn Parser>,
    mut metadata: Metadata,
    context: &mut ParseContext,
    suppress_exception: bool,
) -> Vec<Metadata> {
    let wrapper = RecursiveParserWrapper::new(parser);
    let mut handler = RecursiveParserWrapperHandler::new(validating_factory(HandlerType::Xml));
    if let Err(e) = wrapper.parse(tis, &mut handler, &mut metadata, context)
        && !suppress_exception
    {
        panic!("parse failed: {e:?}");
    }
    handler.get_metadata_list()
}

/// `getRecursiveMetadata(filePath, context, suppressException)`.
pub fn get_recursive_metadata_suppress(
    name: &str,
    context: &mut ParseContext,
    suppress_exception: bool,
) -> Vec<Metadata> {
    let mut tis = TikaInputStream::from_path(&test_document(name)).unwrap();
    get_recursive_metadata_with(
        &mut tis,
        auto_detect_parser(),
        Metadata::new(),
        context,
        suppress_exception,
    )
}

/// `getRecursiveMetadata(filePath)` (and `(filePath, context)`): the
/// resource name set, failures not suppressed.
pub fn get_recursive_metadata(name: &str, context: &mut ParseContext) -> Vec<Metadata> {
    let mut metadata = Metadata::new();
    let file_name = name.rsplit('/').next().unwrap();
    metadata.set(&tika_core_properties::RESOURCE_NAME_KEY, file_name);
    let mut tis = TikaInputStream::from_path(&test_document(name)).unwrap();
    get_recursive_metadata_with(&mut tis, auto_detect_parser(), metadata, context, false)
}

/// `XMLResult`.
pub struct XmlResult {
    pub xml: String,
    pub metadata: Metadata,
}

/// `getXML(filePath, context)`: through a `StrictXHTMLValidator`.
pub fn get_xml(name: &str, context: &mut ParseContext) -> Result<XmlResult, TikaError> {
    let mut metadata = Metadata::new();
    let mut tis = TikaInputStream::from_path(&test_document(name))?;
    let mut xml = ToXmlContentHandler::new();
    {
        let mut handler = StrictXhtmlValidator::new(&mut xml);
        auto_detect_parser().parse(&mut tis, &mut handler, &mut metadata, context)?;
    }
    Ok(XmlResult {
        xml: xml.as_string(),
        metadata,
    })
}

/// `assertContainsCount(needle, haystack, targetCount)`.
pub fn assert_contains_count(needle: &str, haystack: &str, target_count: usize) {
    let mut count = 0;
    let mut from = 0;
    while let Some(i) = haystack[from..].find(needle) {
        count += 1;
        from += i + needle.chars().next().map_or(1, char::len_utf8);
    }
    assert_eq!(
        target_count, count,
        "found {count} but should have found: {target_count}"
    );
}
