// SPDX-License-Identifier: Apache-2.0

//! Port of `JunkDetectorSmokeTest`: the bundled model meets minimum quality
//! thresholds.

mod common;

use common::{JavaRandom, decode, get_bytes};
use tika_core::quality::TextQualityDetector;
use tika_ml_junkdetect::JunkDetector;

fn detector() -> JunkDetector {
    JunkDetector::load_from_classpath().unwrap()
}

/// `new String(bytes, ISO_8859_1)`.
fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

// Java: JunkDetectorSmokeTest#testServiceLoaderFindsTheBundledDetector
#[test]
fn test_service_loader_finds_the_bundled_detector() {
    let detectors = tika_ml_junkdetect::text_quality_detectors();
    let detector = detectors.first().unwrap();
    assert!(
        !detector
            .score("The quick brown fox jumps over the lazy dog.")
            .is_unknown()
    );
}

// Java: JunkDetectorSmokeTest#cleanVsGarbage
/// Clean English scores higher than random high bytes read as ISO-8859-1.
#[test]
fn clean_vs_garbage() {
    let clean =
        "The quick brown fox jumps over the lazy dog. Pack my box with five dozen liquor jugs.";
    let mut garbage = [0u8; 80];
    JavaRandom::new(42).next_bytes(&mut garbage);
    for b in &mut garbage {
        *b |= 0x80;
    }
    let d = detector();
    let (c, g) = (d.score(clean), d.score(&latin1(&garbage)));
    assert!(
        c.get_z_score() > g.get_z_score(),
        "Clean text should score higher than garbage: {c} / {g}"
    );
}

/// Reverses at code point granularity.
fn reverse_string(s: &str) -> String {
    s.chars().rev().collect()
}

// Java: JunkDetectorSmokeTest#forwardVsReversedArabic
#[test]
fn forward_vs_reversed_arabic() {
    let arabic = "اللغة العربية جميلة وغنية بالمفردات والتعبيرات";
    let d = detector();
    let (fwd, rev) = (d.score(arabic), d.score(&reverse_string(arabic)));
    assert!(
        fwd.get_z_score() > rev.get_z_score(),
        "Forward Arabic should score higher than character-reversed Arabic: {fwd} / {rev}"
    );
}

// Java: JunkDetectorSmokeTest#cp1252VsCp1257OnBalticText
#[test]
fn cp1252_vs_cp1257_on_baltic_text() {
    let bytes = get_bytes("Lietuvių kalba yra labai graži ir turtinga", "windows-1257");
    let result = detector().compare(
        "cp1252",
        &decode(&bytes, "windows-1252"),
        "cp1257",
        &decode(&bytes, "windows-1257"),
    );
    assert_eq!("cp1257", result.winner(), "{result}");
    // weak: the pooled Latin model dilutes Baltic-specific n-grams
    assert!(result.delta() > 0.05, "delta={}", result.delta());
}

// Java: JunkDetectorSmokeTest#cp1252VsCp1251OnRussianText
#[test]
fn cp1252_vs_cp1251_on_russian_text() {
    let bytes = get_bytes(
        "Русский язык является одним из восточнославянских языков",
        "windows-1251",
    );
    let result = detector().compare(
        "cp1252",
        &decode(&bytes, "windows-1252"),
        "cp1251",
        &decode(&bytes, "windows-1251"),
    );
    assert_eq!("cp1251", result.winner(), "{result}");
    assert!(result.delta() > 1.0, "delta={}", result.delta());
}

fn shuffled(bytes: &[u8], seed: i64) -> Vec<u8> {
    let mut copy = bytes.to_vec();
    let mut rng = JavaRandom::new(seed);
    for i in (1..copy.len()).rev() {
        let j = rng.next_usize(i + 1);
        copy.swap(i, j);
    }
    copy
}

// Java: JunkDetectorSmokeTest#cleanVsShuffledCjk
#[test]
fn clean_vs_shuffled_cjk() {
    let japanese = "日本語は美しい言語であり、世界中で約1億3千万人が話している。";
    let shuffled_text = latin1(&shuffled(japanese.as_bytes(), 42));
    let d = detector();
    let (c, s) = (d.score(japanese), d.score(&shuffled_text));
    assert!(c.get_z_score() > s.get_z_score(), "{c} / {s}");
}

// Java: JunkDetectorSmokeTest#shiftJisZipEntryNameVsUtf8
/// A 9-byte Shift-JIS zip entry name beats its UTF-8 mojibake.
#[test]
fn shift_jis_zip_entry_name_vs_utf8() {
    let sjis = get_bytes("テスト.tx", "Shift_JIS");
    assert_eq!(
        9,
        sjis.len(),
        "fixture sanity: expect exactly 9 Shift-JIS bytes"
    );
    let result = detector().compare(
        "Shift-JIS",
        &decode(&sjis, "Shift_JIS"),
        "UTF-8",
        &decode(&sjis, "UTF-8"),
    );
    assert_eq!("Shift-JIS", result.winner(), "{result}");
}

// Java: JunkDetectorSmokeTest#singleCjkCharDoesNotNaNPoisonScore
#[test]
fn single_cjk_char_does_not_nan_poison_score() {
    let text = "The quick brown 中 fox jumps over the lazy dog. Pack 中 my box with five dozen liquor jugs.";
    let score = detector().score(text);
    assert!(!score.is_unknown(), "{score}");
}

// Java: JunkDetectorSmokeTest#supplementaryPlaneCharSurvivesScoring
#[test]
fn supplementary_plane_char_survives_scoring() {
    let score = detector().score("Hello world 😀 this is some plain English text.");
    assert!(!score.is_unknown(), "{score}");
}

// Java: JunkDetectorSmokeTest#utf16BeatsItsNulInterleavedSingleByteDecode
/// UTF-16 read as a single-byte charset interleaves NULs: the pairwise head
/// prefers the UTF-16 decode well above the deferral threshold, and the
/// NUL-interleaved decode scores as junk.
#[test]
fn utf16_beats_its_nul_interleaved_single_byte_decode() {
    let d = detector();
    let m = d.get_model();
    for t in [
        "The ministry was founded in Paris, where it has resided ever since the reform.",
        "Москва является столицей России и крупнейшим городом страны.",
        "東京は日本の首都であり、多くの人々がここで働いています。",
    ] {
        for enc in ["UTF-16LE", "UTF-16BE"] {
            let b = get_bytes(t, enc);
            let good = decode(&b, enc);
            for wrong in ["windows-1252", "windows-1251", "GB18030"] {
                let bad = decode(&b, wrong);
                let logit = m.pairwise_logit(&good, &bad);
                let floor = 2.0 * f64::from(m.get_defer_threshold()).max(1.0);
                assert!(logit > floor, "{enc} vs {wrong}: {logit}");
                assert!(
                    m.score(&bad).get_logit() < 0.0,
                    "{enc} read as {wrong} should be junk"
                );
            }
        }
    }
}
