// SPDX-License-Identifier: Apache-2.0

//! Port of `ExceptionReportingParseTest`. Rust traces have no stack frames
//! (see `utils::exception_utils`), so `assertLevel`'s `\tat ` check is not
//! ported.

mod common;

use common::mock::{get_recursive_metadata_suppress, get_xml};
use tika_core::config::{ExceptionReporting, ExceptionReportingLevel};
use tika_core::metadata::tika_core_properties;
use tika_core::parser::ParseContext;

const MESSAGE: &str = "another null pointer exception";
const CLASS: &str = "java.lang.NullPointerException";

const LEVELS: [ExceptionReportingLevel; 3] = [
    ExceptionReportingLevel::Redacted,
    ExceptionReportingLevel::MessageRedacted,
    ExceptionReportingLevel::Full,
];

fn context(level: ExceptionReportingLevel, max_length: i32) -> ParseContext {
    let mut context = ParseContext::new();
    context.set(Some(ExceptionReporting::new(level, max_length)));
    context
}

fn assert_level(level: ExceptionReportingLevel, trace: Option<&str>) {
    let trace = trace.expect("a trace");
    assert!(trace.contains(CLASS), "{trace}");
    assert_eq!(
        level == ExceptionReportingLevel::Full,
        trace.contains(MESSAGE),
        "{level:?}:\n{trace}"
    );
}

// Java: ExceptionReportingParseTest#rmetaContainer
#[test]
fn rmeta_container() {
    for level in LEVELS {
        let list =
            get_recursive_metadata_suppress("embedded_then_npe.xml", &mut context(level, -1), true);
        let trace = list[0].get(&tika_core_properties::CONTAINER_EXCEPTION);
        assert_level(level, trace);
        // the wrapper is kept: it names the failing parser and matches pipes
        // output
        let trace = trace.unwrap();
        assert!(
            trace.starts_with("org.apache.tika.exception.TikaException"),
            "{trace}"
        );
    }
}

// Java: ExceptionReportingParseTest#rmetaEmbedded
#[test]
fn rmeta_embedded() {
    for level in LEVELS {
        let list =
            get_recursive_metadata_suppress("embedded_with_npe.xml", &mut context(level, -1), true);
        assert_eq!(2, list.len(), "{list:?}");
        assert_level(
            level,
            list[1].get(&tika_core_properties::EMBEDDED_EXCEPTION),
        );
    }
}

// Java: ExceptionReportingParseTest#concatenateEmbedded
#[test]
fn concatenate_embedded() {
    for level in LEVELS {
        let result = get_xml("embedded_with_npe.xml", &mut context(level, -1)).unwrap();
        let traces = result
            .metadata
            .get_values(&tika_core_properties::EMBEDDED_EXCEPTION);
        assert_eq!(1, traces.len(), "{traces:?}");
        assert_level(level, Some(&traces[0]));
    }
}

// Java: ExceptionReportingParseTest#maxLengthBounds
#[test]
fn max_length_bounds() {
    for level in LEVELS {
        let list =
            get_recursive_metadata_suppress("embedded_with_npe.xml", &mut context(level, 40), true);
        let trace = list[1]
            .get(&tika_core_properties::EMBEDDED_EXCEPTION)
            .unwrap();
        assert!(trace.ends_with("...[truncated]"), "{trace}");
        assert!(!trace.contains(MESSAGE));
    }
}
