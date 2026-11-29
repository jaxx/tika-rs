// SPDX-License-Identifier: Apache-2.0

//! Port of `HashedNgramEncodingDetectorTest`: the binary veto (text-like
//! UTF-8 never gets the `binary` class).

mod common;

use common::JavaRandom;
use tika_encoding_detector_mojibuster::hashed_ngram_encoding_detector::{
    HashedNgramEncodingDetector, default_model, is_text_like_utf8, to_java_charset_name,
};

const GREEK: &str = "Η Ελλάδα είναι χώρα της νοτιοανατολικής Ευρώπης.";

fn detector() -> HashedNgramEncodingDetector {
    HashedNgramEncodingDetector::new().unwrap()
}

fn assert_utf8(probe: &[u8]) {
    let results = detector().detect(probe);
    assert!(!results.is_empty());
    assert_eq!("UTF-8", results[0].get_charset().name(), "{results:?}");
    assert_eq!(1.0, results[0].get_confidence());
}

/// The first `len` bytes of `text`, which must end inside a multi-byte
/// char.
fn crop(text: &str, len: usize) -> Vec<u8> {
    let full = text.as_bytes();
    assert_eq!(0x80, full[len] & 0xC0, "crop must cut a character");
    full[..len].to_vec()
}

fn raw_top(probe: &[u8]) -> &'static str {
    let model = default_model();
    let mut logits = vec![0f32; model.num_classes()];
    assert!(model.logits(probe, 0, probe.len(), &mut logits));
    let mut top = 0;
    for c in 1..logits.len() {
        if logits[c] > logits[top] {
            top = c;
        }
    }
    &model.labels()[top]
}

// Java: HashedNgramEncodingDetectorTest#greekCropCutMidCharacterIsUtf8
#[test]
fn greek_crop_cut_mid_character_is_utf8() {
    assert_utf8(&crop(GREEK, 32));
}

// Java: HashedNgramEncodingDetectorTest#japaneseCropCutMidCharacterIsUtf8
#[test]
fn japanese_crop_cut_mid_character_is_utf8() {
    assert_utf8(&crop(
        "日本は東アジアに位置する島国であり、首都は東京である。",
        16,
    ));
}

// Java: HashedNgramEncodingDetectorTest#textLikeSymbolRunIsVetoedToUtf8
#[test]
fn text_like_symbol_run_is_vetoed_to_utf8() {
    let probe = "↦⇙⇙ ⇽⇻".as_bytes();
    assert_eq!(
        "binary",
        raw_top(probe),
        "probe no longer exercises the veto"
    );
    assert_utf8(probe);
}

// Java: HashedNgramEncodingDetectorTest#binaryWithNulsStaysBinary
#[test]
fn binary_with_nuls_stays_binary() {
    let mut probe = [0u8; 64];
    JavaRandom::new(42).next_bytes(&mut probe);
    for i in (0..probe.len()).step_by(4) {
        probe[i] = 0;
    }
    assert_eq!("binary", raw_top(&probe));
    assert!(detector().detect(&probe).is_empty());
}

// Java: HashedNgramEncodingDetectorTest#utf8WithDisallowedControlMayBeBinary
#[test]
fn utf8_with_disallowed_control_may_be_binary() {
    for control in [0x01u8, 0x0B, 0x1F] {
        let mut probe = crop(GREEK, 32);
        *probe.last_mut().unwrap() = control;
        assert!(!is_text_like_utf8(&probe));
        // not text-like: the veto leaves the model's call alone
        let results = detector().detect(&probe);
        if raw_top(&probe) == "binary" {
            assert!(results.is_empty());
        } else {
            assert!(!results.is_empty());
            assert_eq!(
                to_java_charset_name(raw_top(&probe)),
                results[0].get_charset().name()
            );
        }
    }
}

// Java: HashedNgramEncodingDetectorTest#textLikeRule
#[test]
fn text_like_rule() {
    assert!(is_text_like_utf8(&[]));
    assert!(is_text_like_utf8(b"a\t\n\x0c\r\x1b\x7f b"));
    assert!(is_text_like_utf8(&[b'a', 0xE4, 0xB8, 0xAD]));
    // valid prefixes cut at the end
    assert!(is_text_like_utf8(&[b'a', 0xE4]));
    assert!(is_text_like_utf8(&[b'a', 0xE4, 0xB8]));
    assert!(is_text_like_utf8(&[b'a', 0xF0, 0x9F, 0x98]));
    assert!(!is_text_like_utf8(&[b'a', 0x00, b'b']));
    assert!(!is_text_like_utf8(&[b'a', 0x0B, b'b']));
    // a probe starting mid-character is not text-like
    assert!(!is_text_like_utf8(&[0xB8, 0xAD, b'a']));
    // truncated tails whose bytes so far are already invalid
    assert!(!is_text_like_utf8(&[b'a', 0xE0, 0x80]));
    assert!(!is_text_like_utf8(&[b'a', 0xED, 0xA0]));
    assert!(!is_text_like_utf8(&[b'a', 0xF4, 0x90]));
    // overlong, invalid lead, cut sequence followed by more bytes
    assert!(!is_text_like_utf8(&[0xC0, 0xAF]));
    assert!(!is_text_like_utf8(&[0xF5, 0x80]));
    assert!(!is_text_like_utf8(&[0xE4, b'a', 0xE4, 0xB8]));
}
