// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.strings`.

mod latin1_strings_parser;
mod strings_config;
mod strings_parser;

pub use latin1_strings_parser::Latin1StringsParser;
pub use strings_config::{StringsConfig, StringsEncoding};
pub use strings_parser::StringsParser;
