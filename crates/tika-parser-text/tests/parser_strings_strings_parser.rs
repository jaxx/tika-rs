// SPDX-License-Identifier: Apache-2.0

//! Port of `StringsParserTest`. It needs the `strings` command (Java:
//! `assumeTrue(canRun())`); without it the test passes without checking.

mod common;

use common::test_document;
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{BodyContentHandler, ContentHandler};
use tika_core::utils::process_utils;
use tika_parser_text::strings::{StringsConfig, StringsParser};

/// `canRun()`: whether `strings --version` runs.
fn can_run() -> bool {
    let prog = format!(
        "{}{}",
        StringsParser::new().get_default_config().get_strings_path(),
        StringsParser::get_strings_prog()
    );
    process_utils::check_command(&[&prog, "--version"], &[])
}

// Java: StringsParserTest#testParse
#[test]
fn test_parse() {
    if !can_run() {
        eprintln!("skipped: no `strings` command");
        return;
    }
    let content = ["CLASSNO", "TITLE", "ITEMNO", "LISTNO", "LISTDATE"];
    let mut parser = StringsParser::new();
    parser.initialize();
    let mut handler = BodyContentHandler::default();
    let mut metadata = Metadata::new();
    let mut context = ParseContext::new();
    context.set(Some(StringsConfig::new()));
    let mut tis = TikaInputStream::from_path(&test_document("testOCTET_header.dbase3")).unwrap();
    // Java prints a failure and goes on to the assertions
    if let Err(e) = parser.parse(&mut tis, &mut handler, &mut metadata, &mut context) {
        eprintln!("{e}");
    }
    let text = handler.as_string();
    for word in content {
        assert!(text.contains(word), "can't find {word}");
    }
    // Java compares the metadata names without asserting; the names it
    // gets are these (the `file` output is never kept)
    assert_eq!(Some("4"), metadata.get("strings:min-len"));
    assert!(
        metadata
            .get("strings:encoding")
            .is_some_and(|e| e.starts_with("org.apache.tika.parser.strings.StringsConfig@"))
    );
    assert_eq!(None, metadata.get("strings:file_output"));
    assert!(metadata.get("strings:length").is_some());
}

/// Before `initialize()` the parser writes nothing.
#[test]
fn uninitialized_writes_nothing() {
    let mut handler = BodyContentHandler::default();
    let mut metadata = Metadata::new();
    StringsParser::new()
        .parse(
            &mut TikaInputStream::from_bytes(b"some printable text".to_vec()),
            &mut handler,
            &mut metadata,
            &mut ParseContext::new(),
        )
        .unwrap();
    assert_eq!("", handler.as_string());
    assert_eq!(0, metadata.len());
}
