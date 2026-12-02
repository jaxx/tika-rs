// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser` (as needed so far).

mod abstract_encoding_detector_parser;
mod abstract_external_process_parser;
mod auto_detect_parser;
mod composite_parser;
mod default_parser;
mod delegating_parser;
pub mod enricher;
mod error_parser;
pub mod external;
pub mod hook;
pub mod inference;
pub mod multiple;
pub mod pages;
mod parse_context;
mod parse_record;
#[allow(clippy::module_inception)]
mod parser;
mod parser_post_processor;
mod parsing_reader;
mod password_provider;
mod recursive_parser_wrapper;
mod regex_capture_parser;

pub use abstract_encoding_detector_parser::{
    AbstractEncodingDetectorParser, inject_encoding_detector,
};
pub use abstract_external_process_parser::AbstractExternalProcessParser;
pub use auto_detect_parser::{
    AutoDetectParser, AutoDetectParserConfig, MetadataOnlyParse, ParsingIntent,
};
pub use composite_parser::{CompositeParser, ParserMap};
pub use default_parser::DefaultParser;
pub use delegating_parser::DelegatingParser;
pub use error_parser::ErrorParser;
pub use parse_context::ParseContext;
pub use parse_context::WriteLimiterFactory;
pub use parse_record::ParseRecord;
pub use parser::{EmptyParser, MimeFilteringDecorator, Parser, ParserDecorator, is_enricher};
pub use parser_post_processor::{ParserPostProcessor, RenderingParser};
pub use parsing_reader::{ParsingReader, ParsingTask};
pub use password_provider::{PasswordProvider, SimplePasswordProvider};
pub use recursive_parser_wrapper::RecursiveParserWrapper;
pub use regex_capture_parser::{RegexCaptureParser, RegexCaptureParserConfig};
