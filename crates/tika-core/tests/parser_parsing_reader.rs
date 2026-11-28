// SPDX-License-Identifier: Apache-2.0

//! `ParsingReaderTest` (tika-parsers-standard integration tests). The port
//! has no TXT, XML or Excel parser yet, so those tests run with a stub
//! parser that sends the body text and title the Java parsers give for
//! the test's input (`<p>` paragraphs, as `TXTParser` writes).

use std::collections::BTreeSet;
use std::io::{ErrorKind, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, tika_core_properties};
use tika_core::mime::MediaType;
use tika_core::parser::{ParseContext, Parser, ParsingReader};
use tika_core::sax::{ContentHandler, XhtmlContentHandler};

/// Sends `paragraphs` as `<p>` elements after setting `title`; then fails
/// with `failure` if set. Records its thread's name and whether a write
/// failed.
#[derive(Default)]
struct StubParser {
    title: Option<&'static str>,
    paragraphs: Vec<String>,
    failure: Option<fn() -> TikaError>,
    panic: bool,
    thread_name: Mutex<Option<String>>,
    write_failed: AtomicBool,
}

impl Parser for StubParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::new()
    }

    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        *self.thread_name.lock().unwrap() = std::thread::current().name().map(str::to_string);
        if let Some(title) = self.title {
            metadata.set(&tika_core_properties::TITLE, title);
        }
        let mut xhtml = XhtmlContentHandler::with_context(handler, metadata, Some(context));
        let result = (|| {
            xhtml.start_document()?;
            for p in &self.paragraphs {
                xhtml.element("p", p.as_str())?;
            }
            xhtml.end_document()
        })();
        if let Err(e) = result {
            self.write_failed.store(true, Ordering::SeqCst);
            return Err(e);
        }
        if self.panic {
            panic!("stub parser panicked");
        }
        match self.failure {
            Some(f) => Err(f()),
            None => Ok(()),
        }
    }

    fn class_name(&self) -> &'static str {
        "StubParser"
    }
}

fn stub(paragraphs: &[&str]) -> StubParser {
    StubParser {
        paragraphs: paragraphs.iter().map(|p| p.to_string()).collect(),
        ..Default::default()
    }
}

fn reader(parser: StubParser, name: Option<&str>) -> (ParsingReader, Arc<StubParser>) {
    let parser = Arc::new(parser);
    let mut metadata = Metadata::new();
    if let Some(name) = name {
        metadata.set(&tika_core_properties::RESOURCE_NAME_KEY, name);
    }
    let reader = ParsingReader::with_parser(
        parser.clone(),
        TikaInputStream::from_bytes(b"input".to_vec()),
        metadata,
        ParseContext::new(),
    )
    .unwrap();
    (reader, parser)
}

fn read_chars(reader: &mut ParsingReader, expected: &str) {
    for c in expected.chars() {
        assert_eq!(Some(c), reader.read_char().unwrap());
    }
}

// Java: ParsingReaderTest#testPlainText
#[test]
fn test_plain_text() {
    let (mut reader, _) = reader(stub(&["test content"]), Some("test.txt"));
    read_chars(&mut reader, "test content\n");
    assert_eq!(None, reader.read_char().unwrap());
    reader.close();
    // Java then checks the stream was read to its end: the reader owns
    // the stream here
}

// Java: ParsingReaderTest#testXML
#[test]
fn test_xml() {
    // XMLParser's body text for "<doc>test <span>content</span></doc>"
    let (mut reader, _) = reader(stub(&[" test  content"]), Some("test.xml"));
    read_chars(&mut reader, " test  content\n");
    assert_eq!(None, reader.read_char().unwrap());
    reader.close();
}

// Java: ParsingReaderTest#testMetadata
#[test]
fn test_metadata() {
    let parser = StubParser {
        title: Some("Simple Excel document"),
        ..stub(&["Feuil1", "Sample Excel Worksheet"])
    };
    let (mut reader, _) = reader(parser, None);
    // Java's metadata is filled by the time the constructor returns; here
    // it comes back from the reader, which keeps the text
    assert_eq!(
        Some("Simple Excel document"),
        reader.metadata().get(&tika_core_properties::TITLE)
    );
    // Check that the internal buffering isn't broken
    read_chars(&mut reader, "Feuil1");
}

// Java: ParsingReaderTest#testZeroByte
#[test]
fn test_zero_byte() {
    let mut r = ParsingReader::new(TikaInputStream::from_bytes(Vec::new())).unwrap();
    assert_eq!(None, r.read_char().unwrap());
}

#[test]
fn read_gives_utf8_and_names_the_thread() {
    let (mut reader, parser) = reader(stub(&["née", "ok"]), Some("a.txt"));
    let mut text = String::new();
    reader.read_to_string(&mut text).unwrap();
    assert_eq!("née\nok\n", text);
    assert_eq!(
        Some("Apache Tika: a.txt"),
        parser.thread_name.lock().unwrap().as_deref()
    );
}

#[test]
fn unnamed_thread() {
    let (mut reader, parser) = reader(stub(&["x"]), None);
    reader.metadata();
    assert_eq!(
        Some("Apache Tika"),
        parser.thread_name.lock().unwrap().as_deref()
    );
}

#[test]
fn failure_follows_the_text() {
    let parser = StubParser {
        failure: Some(|| TikaError::tika("broken")),
        ..stub(&["before"])
    };
    let (mut reader, _) = reader(parser, None);
    read_chars(&mut reader, "before\n");
    let e = reader.read_char().unwrap_err();
    assert!(matches!(
        TikaError::carried_by(&e),
        Some(TikaError::Tika { .. })
    ));
    assert_eq!("broken", e.to_string());
    // every later read fails too
    assert_eq!("broken", reader.read_char().unwrap_err().to_string());
}

#[test]
fn io_failure_is_the_io_error() {
    let parser = StubParser {
        failure: Some(|| TikaError::Io(std::io::Error::new(ErrorKind::UnexpectedEof, "short"))),
        ..stub(&[])
    };
    let (mut reader, _) = reader(parser, None);
    let e = reader.read_char().unwrap_err();
    assert_eq!(ErrorKind::UnexpectedEof, e.kind());
    assert_eq!("short", e.to_string());
}

#[test]
fn panic_is_a_failure() {
    let parser = StubParser {
        panic: true,
        ..stub(&["x"])
    };
    let (mut reader, _) = reader(parser, None);
    read_chars(&mut reader, "x\n");
    let e = reader.read_char().unwrap_err();
    assert!(matches!(
        TikaError::carried_by(&e),
        Some(TikaError::Runtime { .. })
    ));
}

#[test]
fn close_stops_the_parse() {
    let paragraphs: Vec<String> = (0..1000).map(|i| format!("paragraph {i}")).collect();
    let parser = Arc::new(StubParser {
        paragraphs,
        ..Default::default()
    });
    let mut handle = None;
    let mut reader = ParsingReader::with_executor(
        parser.clone(),
        TikaInputStream::from_bytes(Vec::new()),
        Metadata::new(),
        ParseContext::new(),
        |task| handle = Some(std::thread::spawn(task)),
    )
    .unwrap();
    read_chars(&mut reader, "paragraph 0\n");
    reader.close();
    handle.unwrap().join().unwrap();
    assert!(parser.write_failed.load(Ordering::SeqCst));
}

#[test]
fn into_parts_returns_metadata_and_context() {
    let parser = StubParser {
        title: Some("T"),
        ..stub(&["x"])
    };
    let (reader, _) = reader(parser, Some("n"));
    let (metadata, _context) = reader.into_parts().unwrap();
    assert_eq!(Some("T"), metadata.get(&tika_core_properties::TITLE));
    assert_eq!(
        Some("n"),
        metadata.get(&tika_core_properties::RESOURCE_NAME_KEY)
    );
}

#[test]
fn read_char_inside_a_char_is_an_error() {
    let (mut reader, _) = reader(stub(&["é"]), None);
    let mut one = [0u8; 1];
    assert_eq!(1, reader.read(&mut one).unwrap());
    assert_eq!(
        ErrorKind::InvalidData,
        reader.read_char().unwrap_err().kind()
    );
}
