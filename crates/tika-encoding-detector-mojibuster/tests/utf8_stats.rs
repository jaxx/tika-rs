// SPDX-License-Identifier: Apache-2.0

//! Port of `Utf8StatsTest`.

use tika_encoding_detector_mojibuster::structural_encoding_rules::{
    Utf8Result, utf8_sequence_length, utf8_stats,
};

// Java: Utf8StatsTest#pureAsciiIsAmbiguousWithNoCounts
#[test]
fn pure_ascii_is_ambiguous_with_no_counts() {
    let s = utf8_stats(b"plain ascii only");
    assert_eq!(0, s.errors());
    assert_eq!(0, s.sequences());
    assert_eq!(Utf8Result::Ambiguous, s.to_result());
}

// Java: Utf8StatsTest#completeSequencesAreLikelyAndCounted
#[test]
fn complete_sequences_are_likely_and_counted() {
    let s = utf8_stats("héllo wörld 中文 😀".as_bytes());
    assert_eq!(0, s.errors());
    assert_eq!(5, s.sequences()); // é ö 中 文 😀
    assert_eq!(Utf8Result::LikelyUtf8, s.to_result());
}

// Java: Utf8StatsTest#truncatedCleanLeadAtEndIsAmbiguousNotError
#[test]
fn truncated_clean_lead_at_end_is_ambiguous_not_error() {
    let s = utf8_stats(&[b'a', b'b', 0xC3]);
    assert_eq!(0, s.errors());
    assert_eq!(0, s.sequences());
    assert!(!s.truncated_tail_invalid());
    assert_eq!(Utf8Result::Ambiguous, s.to_result());
}

// Java: Utf8StatsTest#provablyBadTruncatedTailIsNotUtf8ButNotAnErrorEvent
#[test]
fn provably_bad_truncated_tail_is_not_utf8_but_not_an_error_event() {
    let s = utf8_stats(&[b'a', 0xE0, 0x41]);
    assert_eq!(0, s.errors());
    assert!(s.truncated_tail_invalid());
    assert_eq!(Utf8Result::NotUtf8, s.to_result());
}

// Java: Utf8StatsTest#classicErrorEventsEachCountOnce
#[test]
fn classic_error_events_each_count_once() {
    // F8 lead, orphan continuation, overlong C0, bad-continuation sequence
    let s = utf8_stats(&[0xF8, b'a', 0x80, b'b', 0xC0, b'c', 0xE0, 0x41, 0x41, b'd']);
    assert_eq!(4, s.errors());
    assert_eq!(0, s.sequences());
    assert_eq!(Utf8Result::NotUtf8, s.to_result());
}

// Java: Utf8StatsTest#surrogateAndOverlongThreeByteAreErrors
#[test]
fn surrogate_and_overlong_three_byte_are_errors() {
    let s = utf8_stats(&[0xED, 0xA0, 0x80, 0xE0, 0x80, 0x80]);
    assert_eq!(2, s.errors());
    assert_eq!(0, s.sequences());
}

// Java: Utf8StatsTest#mixedErrorsAndSequencesTallyIndependently
#[test]
fn mixed_errors_and_sequences_tally_independently() {
    // one stray legacy byte before multi-byte content (TIKA-4810)
    let mut probe = vec![0xA9];
    probe.extend_from_slice("সেমি".as_bytes());
    let s = utf8_stats(&probe);
    assert_eq!(1, s.errors());
    assert_eq!(4, s.sequences());
    assert_eq!(Utf8Result::NotUtf8, s.to_result());
}

// Java: Utf8StatsTest#sequenceLengthIsGrammarOnly
#[test]
fn sequence_length_is_grammar_only() {
    assert_eq!(3, utf8_sequence_length(&[0xE0, 0x80, 0x80], 0));
    assert_eq!(2, utf8_sequence_length("é".as_bytes(), 0));
    assert_eq!(0, utf8_sequence_length(&[0xC0, 0x80], 0));
    assert_eq!(0, utf8_sequence_length(&[0xE0, 0xA6], 0));
}
