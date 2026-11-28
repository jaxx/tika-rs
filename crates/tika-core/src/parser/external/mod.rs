// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.external`: a parser that runs an
//! external program.

mod external_parser;
mod external_parser_config;

pub use external_parser::ExternalParser;
pub use external_parser_config::ExternalParserConfig;
