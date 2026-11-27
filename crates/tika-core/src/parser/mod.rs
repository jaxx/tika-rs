// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser` (as needed so far).

mod composite_parser;
mod parse_context;
mod parse_record;
#[allow(clippy::module_inception)]
mod parser;

pub use composite_parser::{CompositeParser, ParserMap};
pub use parse_context::ParseContext;
pub use parse_context::WriteLimiterFactory;
pub use parse_record::ParseRecord;
pub use parser::{EmptyParser, MimeFilteringDecorator, Parser, ParserDecorator, is_enricher};
