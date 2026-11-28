// SPDX-License-Identifier: Apache-2.0

//! `AbstractExternalProcessParser` (no Java test): registered processes
//! are destroyed by `process_utils::destroy_registered` (Java's shutdown
//! hook). In a binary of its own: destroying every registered process
//! would kill the children of concurrent tests.

mod common;

use std::collections::BTreeSet;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::probe;
use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::mime::MediaType;
use tika_core::parser::{AbstractExternalProcessParser, ParseContext, Parser};
use tika_core::sax::ContentHandler;
use tika_core::utils::process_utils;

#[test]
fn probe() {
    probe::run();
}

struct ProcessParser;

impl Parser for ProcessParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::new()
    }

    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        _handler: &mut dyn ContentHandler,
        _metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        Ok(())
    }
}

impl AbstractExternalProcessParser for ProcessParser {}

fn sleeper() -> std::process::Child {
    let line = probe::command(&["sleep=60000"]);
    Command::new(&line[0])
        .args(&line[1..])
        .stdout(Stdio::null())
        .spawn()
        .unwrap()
}

#[test]
fn registered_processes_are_destroyed_and_released_ones_are_not() {
    let parser = ProcessParser;
    let mut released = sleeper();
    let id = parser.register(&released);
    assert_eq!(Some(released.id()), parser.release(&id));
    assert_eq!(None, parser.release(&id), "released once");

    let mut registered = sleeper();
    parser.register(&registered);
    let start = Instant::now();
    process_utils::destroy_registered();
    let status = registered.wait().unwrap();
    assert!(!status.success());
    assert!(start.elapsed() < Duration::from_secs(30));
    assert!(
        released.try_wait().unwrap().is_none(),
        "a released process is not destroyed"
    );
    released.kill().unwrap();
    released.wait().unwrap();
}
