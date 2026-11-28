// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.AbstractExternalProcessParser`.

use std::process::Child;

use crate::parser::Parser;
use crate::utils::process_utils;

/// `AbstractExternalProcessParser`: a parser that runs external processes
/// and registers them while they run, so that
/// [`process_utils::destroy_registered`] (Java's shutdown hook) can end
/// them if the application stops first.
pub trait AbstractExternalProcessParser: Parser {
    /// `register(process)`: the id to [`release`](Self::release) it by.
    fn register(&self, process: &Child) -> String {
        process_utils::register_parser_process(process)
    }

    /// `release(id)`: forgets the process; its pid, if it was registered
    /// (Java returns the `Process`, which the caller holds here).
    fn release(&self, id: &str) -> Option<u32> {
        process_utils::release_parser_process(id)
    }
}
