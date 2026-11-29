// SPDX-License-Identifier: Apache-2.0

//! Port of `HashedNgramEarlyStopTest`: the early stop on long dense
//! probes picks the same top class as scoring everything.

mod common;

use common::get_bytes;
use tika_encoding_detector_mojibuster::hashed_ngram_encoding_detector::default_model;

fn top(logits: &[f32]) -> usize {
    let mut t = 0;
    for c in 1..logits.len() {
        if logits[c] > logits[t] {
            t = c;
        }
    }
    t
}

fn assert_same_top(sentence: &str, tail: &str, charset: &str) {
    let model = default_model();
    // Java's String.length() is UTF-16 units
    let units = sentence.encode_utf16().count();
    let text = sentence.repeat(65536 / units) + tail;
    let probe = get_bytes(&text, charset);
    let mut early = vec![0f32; model.num_classes()];
    let mut full = vec![0f32; model.num_classes()];
    assert!(model.logits(&probe, 0, probe.len(), &mut early));
    assert!(model.logits_with_checkpoint(&probe, 0, probe.len(), &mut full, usize::MAX));
    assert_eq!(
        model.labels()[top(&full)],
        model.labels()[top(&early)],
        "{charset}"
    );
}

// Java: HashedNgramEarlyStopTest#cyrillic
#[test]
fn cyrillic() {
    assert_same_top(
        "Новая программа по профилактике насилия и жестокого обращения с детьми. ",
        "Ёлка № 5. ",
        "windows-1251",
    );
}

// Java: HashedNgramEarlyStopTest#japanese
#[test]
fn japanese() {
    assert_same_top(
        "日本語のテキストです。これは文字コード判定のテストで、長い文書を想定しています。",
        "",
        "Shift_JIS",
    );
}

// Java: HashedNgramEarlyStopTest#arabic
#[test]
fn arabic() {
    assert_same_top(
        "برنامج جديد للوقاية من العنف وإساءة معاملة الأطفال في المدارس. ",
        "",
        "windows-1256",
    );
}

// Java: HashedNgramEarlyStopTest#greekSiblingByteAfterCheckpoint
#[test]
fn greek_sibling_byte_after_checkpoint() {
    // Ά, one of the few letters ISO-8859-7 and windows-1253 place
    // differently, comes late
    assert_same_top(
        "Η πρόληψη της βίας και της κακοποίησης των παιδιών είναι σημαντική. ",
        "Άρθρα για την πρόληψη. ",
        "windows-1253",
    );
}
