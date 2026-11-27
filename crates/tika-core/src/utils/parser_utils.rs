// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.utils.ParserUtils`.

use std::error::Error;

use crate::metadata::{Metadata, tika_core_properties};
use crate::parser::{ParseContext, Parser};
use crate::utils::exception_utils;

/// `cloneMetadata(m)`: a copy via `putAll`.
pub fn clone_metadata(m: &Metadata) -> Metadata {
    let mut clone = Metadata::new();
    clone.put_all(m);
    clone
}

/// `getParserClassname(parser)`: a decorator reports the parser it wraps
/// (one level).
pub fn get_parser_classname(parser: &dyn Parser) -> String {
    match parser.wrapped_parser() {
        Some(wrapped) => wrapped.class_name().to_string(),
        None => parser.class_name().to_string(),
    }
}

/// `recordParserDetails(parser, metadata)`.
pub fn record_parser_details(parser: &dyn Parser, metadata: &mut Metadata) {
    record_parser_details_by_name(&get_parser_classname(parser), metadata);
}

/// `recordParserDetails(parserClassName, metadata)`: add the class to
/// `X-TIKA:Parsed-By` unless already there.
pub fn record_parser_details_by_name(parser_class_name: &str, metadata: &mut Metadata) {
    let parsed_by = &*tika_core_properties::TIKA_PARSED_BY;
    if !metadata
        .get_values(parsed_by)
        .iter()
        .any(|p| p == parser_class_name)
    {
        metadata.add(parsed_by, parser_class_name);
    }
}

/// `recordParserFailure(parser, failure, metadata, context)`: the
/// formatted failure as an embedded exception, and the parser.
pub fn record_parser_failure(
    parser: &dyn Parser,
    failure: &(dyn Error + 'static),
    metadata: &mut Metadata,
    context: Option<&ParseContext>,
) {
    metadata.add(
        &tika_core_properties::EMBEDDED_EXCEPTION,
        &exception_utils::format(failure, context),
    );
    metadata.add(
        &tika_core_properties::EMBEDDED_PARSER,
        &get_parser_classname(parser),
    );
}
