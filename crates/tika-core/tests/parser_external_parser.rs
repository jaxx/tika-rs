// SPDX-License-Identifier: Apache-2.0

//! `ExternalParserInputTest`, plus the parser's content sources, stream
//! handlers, output file and check command. The external program is the
//! test binary run as a probe ([`common::probe`]; Java runs a second JVM,
//! `InputFileProbe`).

mod common;

use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::{panic_msg, probe};
use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, external_process, http_headers};
use tika_core::mime::MediaType;
use tika_core::parser::external::{ExternalParser, ExternalParserConfig};
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{BodyContentHandler, ContentHandler, XhtmlContentHandler};

#[test]
fn probe() {
    probe::run();
}

/// A directory unique to this test.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tika-rs-external-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn parse(config: ExternalParserConfig, document: &Path, metadata: &mut Metadata) -> String {
    let mut handler = BodyContentHandler::default();
    let mut tis = TikaInputStream::from_path(document).unwrap();
    ExternalParser::new(config)
        .parse(&mut tis, &mut handler, metadata, &mut ParseContext::new())
        .unwrap();
    handler.as_string()
}

fn document(dir: &Path) -> PathBuf {
    let document = dir.join("document.bin");
    std::fs::write(&document, "content").unwrap();
    document
}

// Java: ExternalParserInputTest#testInputFileNameAndDirectory
#[test]
fn test_input_file_name_and_directory() {
    let tmp = temp_dir("input");
    let document = document(&tmp);
    std::fs::write(tmp.join("other.bin"), "other").unwrap();
    let mut config = ExternalParserConfig::new();
    config.set_supported_types(["audio/vnd.wave"]);
    config.set_command_line(probe::command(&[&format!(
        "input={}",
        ExternalParser::INPUT_FILE_TOKEN
    )]));
    config.set_return_stdout(true);
    let mut metadata = Metadata::new();
    metadata.set(&http_headers::CONTENT_TYPE, "audio/vnd.wave");
    parse(config, &document, &mut metadata);
    let stdout = metadata
        .get(&external_process::STD_OUT)
        .unwrap()
        .to_string();
    let given = PathBuf::from(&probe::values(&stdout, "arg=")[0]);
    assert_eq!(
        "input.wav",
        given.file_name().unwrap().to_string_lossy(),
        "{stdout}"
    );
    assert!(!given.starts_with(&tmp), "{stdout}");
    assert_eq!(
        vec!["input.wav"],
        probe::values(&stdout, "entry="),
        "{stdout}"
    );
    assert_eq!(
        vec!["content"],
        probe::values(&stdout, "content="),
        "{stdout}"
    );
    std::fs::remove_dir_all(tmp).unwrap();
}

// Java: ExternalParserInputTest#testInputFileExtension
#[test]
fn test_input_file_extension() {
    let mut config = ExternalParserConfig::new();
    assert_eq!(None, config.get_input_file_extension());
    config.set_input_file_extension(Some(".wav"));
    assert_eq!(Some(".wav"), config.get_input_file_extension());
    config.set_input_file_extension(Some(""));
    assert_eq!(Some(""), config.get_input_file_extension());
    for bad in ["a.b", "wav"] {
        let msg = panic_msg(|| ExternalParserConfig::new().set_input_file_extension(Some(bad)));
        assert!(msg.contains("inputFileExtension"), "{msg}");
    }
}

fn echo_config(instructions: &[&str]) -> ExternalParserConfig {
    let mut config = ExternalParserConfig::new();
    config.set_supported_types(["text/x-probe"]);
    config.set_command_line(probe::command(instructions));
    config
}

#[test]
fn stdout_is_the_content_by_default() {
    let tmp = temp_dir("stdout");
    let mut metadata = Metadata::new();
    let text = parse(
        echo_config(&["echo=first|second", "err=complaint"]),
        &document(&tmp),
        &mut metadata,
    );
    // the lines, with a newline between them (none after the last)
    assert!(text.ends_with("\nfirst\nsecond"), "{text:?}");
    assert!(!text.contains("complaint"), "{text:?}");
    assert_eq!(Some("0"), metadata.get(&external_process::EXIT_VALUE));
    assert_eq!(Some("false"), metadata.get(&external_process::IS_TIMEOUT));
    assert_eq!(
        Some("false"),
        metadata.get(&external_process::STD_OUT_IS_TRUNCATED)
    );
    assert_eq!(Some("9"), metadata.get(&external_process::STD_ERR_LENGTH));
    assert_eq!(
        None,
        metadata.get(&external_process::STD_OUT),
        "not returned"
    );
    assert_eq!(None, metadata.get(&external_process::STD_ERR));

    let mut config = echo_config(&["echo=first", "err=complaint", "exit=4"]);
    config.set_content_source(Some("stderr"));
    config.set_return_stderr(true);
    let mut metadata = Metadata::new();
    let text = parse(config, &document(&tmp), &mut metadata);
    assert!(text.contains("complaint"), "{text:?}");
    assert!(!text.contains("first"), "{text:?}");
    assert_eq!(Some("4"), metadata.get(&external_process::EXIT_VALUE));
    assert_eq!(Some("complaint"), metadata.get(&external_process::STD_ERR));

    let mut config = echo_config(&["echo=first"]);
    config.set_content_source(Some("none"));
    let text = parse(config, &document(&tmp), &mut Metadata::new());
    assert!(!text.contains("first"), "{text:?}");
    std::fs::remove_dir_all(tmp).unwrap();
}

/// A stream handler: reads its input and writes it, upper-cased, as a
/// paragraph, noting it in the metadata.
struct Shouting;

impl Parser for Shouting {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::new()
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let mut text = String::new();
        tis.read_to_string(&mut text)?;
        metadata.add_str("shouted", text.trim());
        let shouted = text.to_uppercase();
        let mut xhtml = XhtmlContentHandler::new(handler, metadata);
        xhtml.start_document()?;
        xhtml.element("p", shouted.as_str())?;
        xhtml.end_document()?;
        Ok(())
    }
}

#[test]
fn stream_handlers() {
    let tmp = temp_dir("handlers");
    let mut config = echo_config(&["echo=quiet", "err=hush"]);
    config.set_stdout_handler(Some(Arc::new(Shouting)));
    config.set_stderr_handler(Some(Arc::new(Shouting)));
    let mut metadata = Metadata::new();
    let text = parse(config, &document(&tmp), &mut metadata);
    // the content source's handler writes the body; the other only metadata
    assert!(text.contains("QUIET"), "{text:?}");
    assert!(!text.contains("HUSH"), "{text:?}");
    let shouted = metadata.get_values("shouted");
    assert_eq!(2, shouted.len(), "{shouted:?}");
    assert!(shouted[0].ends_with("quiet"));
    assert_eq!("hush", shouted[1]);
    std::fs::remove_dir_all(tmp).unwrap();
}

#[test]
fn an_output_file_is_the_content_when_named() {
    let tmp = temp_dir("output");
    let token = format!("write={}", ExternalParser::OUTPUT_FILE_TOKEN);
    let text = parse(
        echo_config(&["echo=noise", &token]),
        &document(&tmp),
        &mut Metadata::new(),
    );
    assert!(text.contains("written by the probe\n"), "{text:?}");
    assert!(!text.contains("noise"), "{text:?}");

    let mut config = echo_config(&[&token]);
    config.set_output_file_handler(Some(Arc::new(Shouting)));
    let mut metadata = Metadata::new();
    let text = parse(config, &document(&tmp), &mut metadata);
    assert!(text.contains("WRITTEN BY THE PROBE"), "{text:?}");
    assert_eq!(Some("written by the probe"), metadata.get("shouted"));
    std::fs::remove_dir_all(tmp).unwrap();
}

#[test]
fn the_check_command_gates_the_types() {
    let types = |config: ExternalParserConfig| {
        ExternalParser::new(config)
            .get_supported_types(&ParseContext::new())
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
    };
    let mut config = echo_config(&[]);
    assert_eq!(vec!["text/x-probe"], types(config.clone()), "no check");
    config.set_check_command_line(Some(probe::command(&["exit=0"])));
    assert_eq!(vec!["text/x-probe"], types(config.clone()));
    config.set_check_command_line(Some(probe::command(&["exit=127"])));
    assert!(types(config.clone()).is_empty(), "127 by default");
    config.set_check_command_line(Some(probe::command(&["exit=3"])));
    config.set_check_error_codes(Some(vec![3]));
    assert!(types(config.clone()).is_empty());
    config.set_check_command_line(Some(["no-such-program-tika-rs"]));
    assert!(types(config).is_empty());
    assert_eq!(
        "org.apache.tika.parser.external.ExternalParser",
        ExternalParser::default().class_name()
    );
    assert_eq!(60000, ExternalParserConfig::new().get_timeout_millis());
}
