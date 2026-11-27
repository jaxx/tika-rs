// SPDX-License-Identifier: Apache-2.0

//! Port of `ExceptionUtilsTest` for what a Rust error has: a cause chain
//! (no stack frames, suppressed exceptions or cycles).

use std::io;

use tika_core::config::{ExceptionReporting, ExceptionReportingLevel as Level};
use tika_core::error::TikaError;
use tika_core::parser::ParseContext;
use tika_core::utils::exception_utils::{format, format_with, get_filtered_stack_trace};

const MESSAGES: [&str; 3] = ["outer secret", "middle secret", "inner secret"];

/// TikaException → SAXException → IOException (Java's test chain swaps
/// the suppressed exception and `IllegalStateException`, which have no
/// counterpart, for a SAX link).
fn chain() -> TikaError {
    let inner = io::Error::other(MESSAGES[2]);
    let middle = TikaError::sax(MESSAGES[1]).with_source(inner);
    TikaError::tika(MESSAGES[0]).with_source(middle)
}

fn fmt(e: &TikaError, level: Level) -> String {
    format_with(
        e,
        Some(&ExceptionReporting::new(
            level,
            ExceptionReporting::UNLIMITED,
        )),
    )
}

fn assert_no_messages(s: &str) {
    for m in MESSAGES {
        assert!(!s.contains(m), "must not contain '{m}':\n{s}");
    }
}

// Java: ExceptionUtilsTest#fullMatchesPrintStackTrace (the trace without
// frames)
#[test]
fn full_matches_print_stack_trace() {
    assert_eq!(
        "org.apache.tika.exception.TikaException: outer secret\n\
         Caused by: org.xml.sax.SAXException: middle secret\n\
         Caused by: java.io.IOException: inner secret\n",
        fmt(&chain(), Level::Full)
    );
}

// Java: ExceptionUtilsTest#messageRedactedEqualsFullMinusMessages
#[test]
fn message_redacted_equals_full_minus_messages() {
    let redacted = fmt(&chain(), Level::MessageRedacted);
    assert_no_messages(&redacted);
    assert!(redacted.contains("Caused by: java.io.IOException\n"));
    let full = fmt(&chain(), Level::Full);
    let expected: String = full
        .lines()
        .map(|l| match l.rfind(": ") {
            Some(i) => format!("{}\n", &l[..i]),
            None => format!("{l}\n"),
        })
        .collect();
    assert_eq!(expected, redacted);
}

// Java: ExceptionUtilsTest#redactedIsClassChainOnly
#[test]
fn redacted_is_class_chain_only() {
    let s = fmt(&chain(), Level::Redacted);
    assert_no_messages(&s);
    assert_eq!(
        "org.apache.tika.exception.TikaException\n\
         Caused by: org.xml.sax.SAXException\n\
         Caused by: java.io.IOException\n",
        s
    );
}

// Java: ExceptionUtilsTest#cyclicCauseTerminates — not portable: Rust
// errors own their causes, so a chain cannot cycle.

// Java: ExceptionUtilsTest#deepChainCapped
#[test]
fn deep_chain_capped() {
    let mut t = TikaError::tika("leaf");
    for i in 0..200 {
        t = TikaError::tika(format!("level {i}")).with_source(t);
    }
    let s = fmt(&t, Level::Redacted);
    assert!(s.contains("cause chain truncated"));
    let causes = s.lines().filter(|l| l.starts_with("Caused by: ")).count();
    assert_eq!(64, causes, "cause chain must stop at MAX_CAUSE_DEPTH");
}

// Java: ExceptionUtilsTest#maxLengthTruncates
#[test]
fn max_length_truncates() {
    let t = chain();
    let s = format_with(&t, Some(&ExceptionReporting::new(Level::Full, 50)));
    assert!(s.starts_with(&fmt(&t, Level::Full)[..50]));
    assert!(s.ends_with("...[truncated]"));
    assert_eq!(50 + "...[truncated]".len(), s.len());
}

// Java: ExceptionUtilsTest#maxLengthDoesNotSplitSurrogatePair
#[test]
fn max_length_does_not_split_surrogate_pair() {
    let t = TikaError::tika("x😀yyyyyyyy");
    // the cut lands between the two UTF-16 units of the emoji
    let cut = "org.apache.tika.exception.TikaException: x".len() as i32 + 1;
    let s = format_with(&t, Some(&ExceptionReporting::new(Level::Full, cut)));
    assert!(s.ends_with("x...[truncated]"), "{s}");
}

// Java: ExceptionUtilsTest#nullContextIsFull
#[test]
fn null_context_is_full() {
    let t = chain();
    let full = fmt(&t, Level::Full);
    assert_eq!(full, format(&t, None));
    assert_eq!(full, format(&t, Some(&ParseContext::new())));
}

// Java: ExceptionUtilsTest#nullReportingIsFull
#[test]
fn null_reporting_is_full() {
    let t = chain();
    assert_eq!(fmt(&t, Level::Full), format_with(&t, None));
}

// Java: ExceptionUtilsTest#getFilteredStackTraceStillUnwrapsBareTikaException
#[test]
fn get_filtered_stack_trace_still_unwraps_bare_tika_exception() {
    let t = chain();
    let cause = std::error::Error::source(&t).unwrap();
    assert_eq!(format(cause, None), get_filtered_stack_trace(&t));
}

// Java: ExceptionUtilsTest#contextPolicyApplies
#[test]
fn context_policy_applies() {
    let mut context = ParseContext::new();
    context.set(Some(ExceptionReporting::new(Level::Redacted, -1)));
    assert_no_messages(&format(&chain(), Some(&context)));
}

#[test]
#[should_panic(expected = "maxLength must be positive or -1 for unlimited, was 0")]
fn zero_max_length_panics() {
    ExceptionReporting::new(Level::Full, 0);
}
