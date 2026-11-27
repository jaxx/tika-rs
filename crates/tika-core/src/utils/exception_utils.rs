// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.utils.ExceptionUtils`: an exception as text
//! for metadata, under the [`ExceptionReporting`] policy.
//!
//! Rust errors have no stack frames, suppressed exceptions or cycles, so
//! the "trace" is the cause chain: one `class: message` line per link,
//! causes prefixed `Caused by: `, with Java class names (see
//! [`java_class_name`]).

use std::error::Error;

use crate::config::{ExceptionReporting, ExceptionReportingLevel};
use crate::error::TikaError;
use crate::io::TaggedIoError;
use crate::parser::ParseContext;

/// `MAX_CAUSE_DEPTH`.
const MAX_CAUSE_DEPTH: usize = 64;
const TRUNCATED: &str = "...[truncated]";

/// The Java class an error stands for: a [`TikaError`]'s own, an
/// `io::Error` is `java.io.IOException`, a stream-tagged one
/// `org.apache.commons.io.TaggedIOException`; anything else
/// `java.lang.Exception`.
pub fn java_class_name(e: &(dyn Error + 'static)) -> &'static str {
    if let Some(t) = e.downcast_ref::<TikaError>() {
        t.java_class_name()
    } else if e.is::<TaggedIoError>() {
        "org.apache.commons.io.TaggedIOException"
    } else if e.is::<std::io::Error>() {
        "java.io.IOException"
    } else {
        "java.lang.Exception"
    }
}

/// `format(t, context)`: under the context's policy (full when none).
pub fn format(e: &(dyn Error + 'static), context: Option<&ParseContext>) -> String {
    format_with(e, Some(&ExceptionReporting::get(context)))
}

/// `format(t, reporting)`: `None` is the default policy.
pub fn format_with(e: &(dyn Error + 'static), reporting: Option<&ExceptionReporting>) -> String {
    let reporting = reporting.copied().unwrap_or_default();
    let messages = reporting.get_level() == ExceptionReportingLevel::Full;
    let mut sb = String::new();
    let mut cur = Some(e);
    let mut depth = 0;
    while let Some(t) = cur {
        if depth > MAX_CAUSE_DEPTH {
            sb.push_str("... cause chain truncated\n");
            break;
        }
        if depth > 0 {
            sb.push_str("Caused by: ");
        }
        sb.push_str(java_class_name(t));
        if messages {
            sb.push_str(": ");
            sb.push_str(&t.to_string());
        }
        sb.push('\n');
        cur = t.source();
        depth += 1;
    }
    truncate(&sb, reporting.get_max_length())
}

/// `getFilteredStackTrace(t)` (deprecated): a plain `TikaException`
/// with a cause is reported as its cause.
pub fn get_filtered_stack_trace(e: &(dyn Error + 'static)) -> String {
    let unwrapped = match e.downcast_ref::<TikaError>() {
        Some(TikaError::Tika { .. }) => e.source().unwrap_or(e),
        _ => e,
    };
    format_with(unwrapped, None)
}

/// `getStackTrace(t)` (deprecated): the full form.
pub fn get_stack_trace(e: &(dyn Error + 'static)) -> String {
    format_with(e, None)
}

/// `truncate(s, maxLength)`: at most `max_length` UTF-16 units plus
/// `...[truncated]`, never splitting a surrogate pair; `-1` keeps all.
pub fn truncate(s: &str, max_length: i32) -> String {
    if max_length < 0 {
        return s.to_string();
    }
    let max = max_length as usize;
    if s.encode_utf16().count() <= max {
        return s.to_string();
    }
    let mut units = 0;
    let mut end = 0;
    for (i, c) in s.char_indices() {
        if units + c.len_utf16() > max {
            break;
        }
        units += c.len_utf16();
        end = i + c.len_utf8();
    }
    format!("{}{TRUNCATED}", &s[..end])
}
