// SPDX-License-Identifier: Apache-2.0

//! JDK XML APIs (`javax.xml.transform`, `javax.xml.parsers.SAXParser`) that Tika's behaviour depends on.

mod html_entities;
pub mod sax_parser;
pub mod serializer;

pub use serializer::{OutputMethod, TransformerHandler};
