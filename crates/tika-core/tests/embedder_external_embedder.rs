// SPDX-License-Identifier: Apache-2.0

//! `ExternalEmbedderInputTest`, plus the metadata arguments, stdin and
//! output-file transport, the exit-value error and `check`. The external
//! program is the test binary run as a probe ([`common::probe`]).

mod common;

use std::path::{Path, PathBuf};

use common::{panic_msg, probe};
use tika_core::embedder::{Embedder, ExternalEmbedder};
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, Property};
use tika_core::parser::ParseContext;

#[test]
fn probe() {
    probe::run();
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tika-rs-embedder-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn embed(embedder: &ExternalEmbedder, document: &Path, metadata: &mut Metadata) -> String {
    let mut out = Vec::new();
    let mut tis = TikaInputStream::from_path(document).unwrap();
    embedder
        .embed(metadata, &mut tis, &mut out, &mut ParseContext::new())
        .unwrap();
    String::from_utf8(out).unwrap()
}

fn document(dir: &Path) -> PathBuf {
    let doc = dir.join("report.txt");
    std::fs::write(&doc, "hello").unwrap();
    doc
}

// Java: ExternalEmbedderInputTest#testInputIsGivenAsInputInItsOwnDirectory
#[test]
fn test_input_is_given_as_input_in_its_own_directory() {
    let dir = temp_dir("input");
    let doc = document(&dir);
    let mut embedder = ExternalEmbedder::new();
    embedder.set_command(probe::command(&[&format!(
        "input={}",
        ExternalEmbedder::INPUT_FILE_TOKEN
    )]));
    embedder.set_metadata_command_arguments(None);
    let out = embed(&embedder, &doc, &mut Metadata::new());
    let given = PathBuf::from(&probe::values(&out, "arg=")[0]);
    let name = given.file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!("input", name.split('.').next().unwrap(), "{out}");
    assert!(!given.starts_with(&dir));
    assert!(!given.parent().unwrap().exists(), "the isolation is gone");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn stdin_in_stdout_out_and_an_output_file() {
    let dir = temp_dir("transport");
    let doc = document(&dir);
    let mut embedder = ExternalEmbedder::new();
    embedder.set_command(probe::command(&["cat="]));
    let out = embed(&embedder, &doc, &mut Metadata::new());
    assert!(out.ends_with("\nhello"), "{out:?}");

    embedder.set_command(probe::command(&[
        "echo=noise",
        &format!("write={}", ExternalEmbedder::OUTPUT_FILE_TOKEN),
    ]));
    let out = embed(&embedder, &doc, &mut Metadata::new());
    assert_eq!("written by the probe", out, "the output file only");
    std::fs::remove_dir_all(dir).unwrap();
}

fn title() -> Property {
    Property::internal_text("embed-test:title")
}

fn keyword() -> Property {
    Property::internal_text("embed-test:keyword")
}

fn metadata() -> Metadata {
    let mut m = Metadata::new();
    m.set(&title(), "Report");
    m.add_str("embed-test:keyword", "a");
    m.add_str("embed-test:keyword", "b");
    m
}

#[test]
fn metadata_segments() {
    let mut embedder = ExternalEmbedder::new();
    embedder.set_metadata_command_arguments(Some(vec![
        (
            title(),
            Some(vec!["-Title".to_string(), "-XMP:Title".to_string()]),
        ),
        (keyword(), Some(vec!["-Keywords".to_string()])),
        (Property::internal_text("embed-test:none"), None),
    ]));
    embedder.set_command_append_operator("+=");
    let mut segments = embedder.get_command_metadata_segments(&metadata());
    segments.sort();
    assert_eq!(
        vec![
            "-Keywords+=a",
            "-Keywords+=b",
            "-Title=Report",
            "-XMP:Title=Report"
        ],
        segments
    );
    embedder.set_quote_assignment_values(true);
    assert!(
        embedder
            .get_command_metadata_segments(&metadata())
            .contains(&"-Title='Report'".to_string())
    );
    assert_eq!(
        "[-a=1, -b=2]",
        ExternalEmbedder::serialize_metadata(Some(&["-a=1".to_string(), "-b=2".to_string()]))
    );
    assert_eq!("", ExternalEmbedder::serialize_metadata(None));
    // no metadata arguments but a name: Java's NullPointerException
    let msg = panic_msg(|| ExternalEmbedder::new().get_command_metadata_segments(&metadata()));
    assert!(msg.contains("null"), "{msg}");
    assert!(
        ExternalEmbedder::new()
            .get_command_metadata_segments(&Metadata::new())
            .is_empty()
    );
}

#[test]
fn metadata_tokens_in_the_command() {
    let dir = temp_dir("tokens");
    let doc = document(&dir);
    let mut embedder = ExternalEmbedder::new();
    embedder.set_metadata_command_arguments(Some(vec![(
        title(),
        Some(vec!["probe:echo".to_string()]),
    )]));
    let mut m = Metadata::new();
    m.set(&title(), "Report");

    // serialized, inside an argument
    embedder.set_command(probe::command(&[&format!(
        "echo=got {}",
        ExternalEmbedder::METADATA_COMMAND_ARGUMENTS_SERIALIZED_TOKEN
    )]));
    let out = embed(&embedder, &doc, &mut m);
    assert!(out.contains("got [probe:echo=Report]\n"), "{out:?}");

    // in place of the token, one argument each
    let mut command = probe::command(&[]);
    command.push(ExternalEmbedder::METADATA_COMMAND_ARGUMENTS_TOKEN.to_string());
    command.push("probe:echo=after".to_string());
    embedder.set_command(command);
    let out = embed(&embedder, &doc, &mut m);
    assert!(out.ends_with("\nReport\nafter\n"), "{out:?}");

    // no token: at the end
    embedder.set_command(probe::command(&["echo=first"]));
    let out = embed(&embedder, &doc, &mut m);
    assert!(out.ends_with("\nfirst\nReport\n"), "{out:?}");

    // without metadata arguments a serialized token stays as it is
    embedder.set_metadata_command_arguments(None);
    embedder.set_command(probe::command(&[&format!(
        "echo={}",
        ExternalEmbedder::METADATA_COMMAND_ARGUMENTS_SERIALIZED_TOKEN
    )]));
    let out = embed(&embedder, &doc, &mut m);
    assert!(out.ends_with("\n${METADATA_SERIALIZED}\n"), "{out:?}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_failing_command_is_a_tika_exception() {
    let dir = temp_dir("failing");
    let doc = document(&dir);
    let mut embedder = ExternalEmbedder::new();
    let command = probe::command(&["err=it broke", "exit=3"]);
    embedder.set_command(command.clone());
    let mut tis = TikaInputStream::from_path(&doc).unwrap();
    let e = embedder
        .embed(
            &mut Metadata::new(),
            &mut tis,
            &mut Vec::new(),
            &mut ParseContext::new(),
        )
        .unwrap_err();
    assert!(e.is_tika_exception());
    let msg = e.to_string();
    assert!(
        msg.contains(&format!(
            "There was an error executing the command line\nExecutable Command:\n\n[{}]\nExecutable Error:\n\n",
            command.join(", ")
        )),
        "{msg}"
    );
    assert!(msg.contains("it broke"), "{msg}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn check() {
    let ok = probe::command(&["exit=0"]);
    let ok: Vec<&str> = ok.iter().map(String::as_str).collect();
    assert!(ExternalEmbedder::check(&ok, &[]));
    // one element: a command line, split on whitespace
    assert!(ExternalEmbedder::check(&[&ok.join(" ")], &[]));
    let missing = probe::command(&["exit=127"]);
    let missing: Vec<&str> = missing.iter().map(String::as_str).collect();
    assert!(!ExternalEmbedder::check(&missing, &[]), "127 by default");
    assert!(ExternalEmbedder::check(&missing, &[1]));
    assert!(!ExternalEmbedder::check(&["no-such-program-tika-rs"], &[]));
    assert_eq!(
        "Empty command",
        panic_msg(|| ExternalEmbedder::check(&[" "], &[]))
    );
    let embedder = ExternalEmbedder::new();
    assert_eq!("sed", embedder.get_command()[0]);
    assert_eq!(", ", embedder.get_command_assignment_delimeter());
    assert!(
        embedder
            .get_supported_embed_types(&ParseContext::new())
            .is_empty()
    );
}
