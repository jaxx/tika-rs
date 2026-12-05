// SPDX-License-Identifier: Apache-2.0

//! Ports of `org.apache.tika.parser.tmx`: Translation Memory eXchange.

mod tmx_content_handler;

pub(crate) use tmx_content_handler::add_attribute_value;
mod tmx_parser;

pub use tmx_parser::TmxParser;
