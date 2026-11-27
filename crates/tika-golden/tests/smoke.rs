// SPDX-License-Identifier: Apache-2.0

//! The goldens parse and point at real input files.

#[test]
fn every_detect_row_has_its_input_file() {
    let ids = tika_golden::corpus_ids();
    for id in &ids {
        let Some(c) = tika_golden::corpus(id) else {
            return;
        };
        for row in c.detect_rows() {
            assert!(c.input(&row.path).is_file(), "{id}: missing {}", row.path);
            assert!(!row.mimetypes.starts_with("ERROR"), "{id}: {}", row.path);
        }
    }
}

#[test]
fn rmeta_strips_volatile_and_java_only_keys() {
    let Some(c) = tika_golden::corpus("tika-parser-text-module") else {
        return;
    };
    let Some(list) = c.rmeta("testTXT_win-1252.txt") else {
        return;
    };
    let first = &list[0];
    assert!(first.contains_key("Content-Type"));
    assert!(!first.contains_key("tk:parse-time-millis"));
    assert!(!first.contains_key("tk:parsed-by"));
}

#[test]
fn stack_traces_reduced_to_header() {
    assert_eq!(
        "org.apache.tika.exception.TikaException: boom",
        tika_golden::stack_trace_header(
            "org.apache.tika.exception.TikaException: boom\n\tat a.B.c(B.java:1)\n"
        )
    );
}
