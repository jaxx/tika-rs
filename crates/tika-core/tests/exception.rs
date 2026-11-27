// SPDX-License-Identifier: Apache-2.0

//! Tests for `tika_core::error` (Java `org.apache.tika.exception`, which has
//! no test class of its own). Ported assertions are marked `// Java:`.

mod common;

use std::error::Error;

use common::panic_msg;
use tika_core::error::{
    EmbeddedLimitType, TikaError, is_write_limit_reached, throw_if_write_limit_reached,
};

// Java: ParsingEmbeddedDocumentExtractorTimeoutTest#testChildTimeoutMessageReportsRequestedAndGranted
#[test]
fn test_child_timeout_message_reports_requested_and_granted() {
    let clipped = TikaError::timeout_with("timed out", 5000, 1200);
    assert!(clipped.is_clipped_by_remaining());
    assert!(clipped.to_string().contains("task remaining"));

    let exhausted = TikaError::timeout_with("timed out", 5000, 5000);
    assert!(!exhausted.is_clipped_by_remaining());
    assert!(exhausted.to_string().contains("budget exhausted"));
}

#[test]
fn timeout_messages_like_java() {
    assert_eq!(
        "timed out: requested=5000ms, granted=1200ms (task remaining)",
        TikaError::timeout_with("timed out", 5000, 1200).to_string()
    );
    let unknown = TikaError::timeout("op timed out");
    assert_eq!("op timed out", unknown.to_string());
    assert!(!unknown.is_clipped_by_remaining());
    assert!(unknown.is_tika_exception());
}

#[test]
fn default_messages_like_java() {
    assert_eq!(
        "Unable to process: content extraction is not allowed",
        TikaError::access_permission().to_string()
    );
    assert_eq!(
        "Unable to process: document is encrypted",
        TikaError::encrypted_document().to_string()
    );
    assert_eq!(
        "Temp file limit of 42 bytes reached; see temp-limits.maxTempBytes",
        TikaError::temp_limit_reached(42).to_string()
    );
    assert_eq!(
        "Your document contained more than 100 characters, and so your requested limit has \
         been reached. To receive the full text of the document, increase your limit. (Text \
         up to the limit is however available).",
        TikaError::write_limit_reached(100).to_string()
    );
    assert_eq!(
        "File is 10 bytes, but 5 is the maximum length allowed.  You can modify maxLength via \
         the setter on the fetcher.",
        TikaError::file_too_long_by(10, 5).to_string()
    );
    assert_eq!(
        "Tried to allocate 10 bytes, but 5 is the maximum allowed. Please open an issue \
         https://issues.apache.org/jira/projects/TIKA if you believe this file is not corrupt.",
        TikaError::memory_limit_exceeded(10, 5).to_string()
    );
}

#[test]
fn embedded_limit_messages_like_java() {
    for (t, msg) in [
        (EmbeddedLimitType::MaxDepth, "Max embedded depth reached: 7"),
        (EmbeddedLimitType::MaxCount, "Max embedded count reached: 7"),
        (
            EmbeddedLimitType::Deadline,
            "Task deadline reached: totalTaskTimeoutMillis=7",
        ),
        (
            EmbeddedLimitType::MaxUnpackBytes,
            "Max unpack bytes reached: maxUnpackBytes=7",
        ),
    ] {
        let e = TikaError::embedded_limit_reached(t, 7);
        assert_eq!(msg, e.to_string());
        assert!(e.is_runtime_exception());
        assert!(!e.is_tika_exception());
    }
    assert_eq!(
        "MAX_UNPACK_BYTES",
        EmbeddedLimitType::MaxUnpackBytes.to_string()
    );
}

#[test]
fn java_hierarchy_predicates() {
    let io: TikaError = std::io::Error::other("disk gone").into();
    assert!(io.is_io_exception() && !io.is_tika_exception());
    assert_eq!("java.io.IOException: disk gone", io.java_to_string());

    let too_long = TikaError::file_too_long("x");
    assert!(too_long.is_io_exception());

    let wl = TikaError::write_limit_reached(1);
    assert!(wl.is_sax_exception() && !wl.is_tika_exception());

    for e in [
        TikaError::tika("m"),
        TikaError::access_permission(),
        TikaError::corrupted_file("m"),
        TikaError::encrypted_document(),
        TikaError::config("m"),
        TikaError::memory_limit("m"),
        TikaError::unsupported_format("m"),
        TikaError::zero_byte_file("m"),
    ] {
        assert!(e.is_tika_exception(), "{e:?}");
        assert!(!e.is_io_exception() && !e.is_sax_exception() && !e.is_runtime_exception());
    }
}

#[test]
fn java_to_string_matches_stack_trace_header() {
    // the first line Java writes into tk:exception:container-exception
    let e = TikaError::tika("Expecting space or asterisk at beginning of record, not:10");
    assert_eq!(
        "org.apache.tika.exception.TikaException: Expecting space or asterisk at beginning of \
         record, not:10",
        e.java_to_string()
    );
    assert_eq!(
        "org.apache.tika.exception.EncryptedDocumentException",
        TikaError::encrypted_document().java_class_name()
    );
}

#[test]
fn cause_chain() {
    let e = TikaError::tika("outer").with_source(std::io::Error::other("inner"));
    assert_eq!("inner", e.source().unwrap().to_string());
    let msg = panic_msg(|| TikaError::zero_byte_file("z").with_source(std::io::Error::other("x")));
    assert_eq!(
        "org.apache.tika.exception.ZeroByteFileException takes no cause",
        msg
    );
}

#[test]
fn write_limit_reached_found_through_causes() {
    let direct = TikaError::write_limit_reached(5);
    assert!(is_write_limit_reached(&direct));

    let wrapped = TikaError::tika("outer")
        .with_source(TikaError::sax("middle").with_source(TikaError::write_limit_reached(5)));
    assert!(is_write_limit_reached(&wrapped));
    match throw_if_write_limit_reached(&wrapped) {
        Err(TikaError::WriteLimitReached { write_limit }) => assert_eq!(5, write_limit),
        other => panic!("{other:?}"),
    }

    let plain = TikaError::tika("x").with_source(std::io::Error::other("y"));
    assert!(!is_write_limit_reached(&plain));
    assert!(throw_if_write_limit_reached(&plain).is_ok());
}
