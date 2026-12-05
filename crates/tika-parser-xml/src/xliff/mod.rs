// SPDX-License-Identifier: Apache-2.0

//! Ports of `org.apache.tika.parser.xliff`: XLIFF 1.2 and its zipped form.

mod xliff12_content_handler;
mod xliff12_parser;
mod xlz_parser;

pub use xliff12_parser::Xliff12Parser;
pub use xlz_parser::XlzParser;
