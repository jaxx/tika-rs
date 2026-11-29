// SPDX-License-Identifier: Apache-2.0

//! The n-gram model, its detector, `WideUnicodeDetector` and
//! `DecodeEquivalence` against Tika 4 on JDK 21
//! (`fixtures/java_ngram_probe.tsv`, from `tools/mojibuster/NgramProbe.java`).

mod common;

use common::unhex;
use tika_core::java::nio::charset::Charset;
use tika_encoding_detector_mojibuster::decode_equivalence::table_for;
use tika_encoding_detector_mojibuster::hashed_ngram_encoding_detector::{
    HashedNgramEncodingDetector, default_model,
};
use tika_encoding_detector_mojibuster::wide_unicode_detector::analyze;

const PROBE: &str = include_str!("fixtures/java_ngram_probe.tsv");

fn lines(kind: &str) -> impl Iterator<Item = Vec<&'static str>> + '_ {
    PROBE
        .lines()
        .filter(move |l| l.split('\t').next() == Some(kind))
        .map(|l| l.split('\t').skip(1).collect())
}

fn bits(x: f32) -> String {
    format!("{:08X}", x.to_bits())
}

#[test]
fn logits_and_candidates_match_java() {
    let model = default_model();
    let detector = HashedNgramEncodingDetector::new().unwrap();
    let mut out = vec![0f32; model.num_classes()];
    let mut n = 0;
    for f in lines("ngram") {
        let input = unhex(f[0]);
        let logits = if model.logits(&input, 0, input.len(), &mut out) {
            out.iter().map(|&x| bits(x)).collect::<Vec<_>>().join(",")
        } else {
            "abstain".to_string()
        };
        assert_eq!(f[1], logits, "logits of {}", f[0]);
        let results = detector.detect(&input);
        let got = if results.is_empty() {
            "-".to_string()
        } else {
            results
                .iter()
                .map(|r| {
                    format!(
                        "{}/{}/{}",
                        r.get_charset().name(),
                        r.get_label(),
                        bits(r.get_confidence())
                    )
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(f[2], got, "candidates of {}", f[0]);
        n += 1;
    }
    assert_eq!(1004, n);
}

#[test]
fn wide_unicode_analysis_matches_java() {
    let mut n = 0;
    for f in lines("wide") {
        let r = analyze(&unhex(f[0]));
        let b = |x: bool| if x { "1" } else { "0" };
        let got = [
            r.charset.map_or("-", |c| c.name()),
            b(r.invalid_utf16_be),
            b(r.invalid_utf16_le),
            b(r.invalid_utf32_be),
            b(r.invalid_utf32_le),
        ];
        assert_eq!(f[1..], got, "input {}", f[0]);
        n += 1;
    }
    assert_eq!(550, n);
}

/// Java charsets with a single-byte table here have none. A new entry is
/// a bug.
/// - `x-JISAutoDetect`: decode-only, so Java skips the encoder check, and
///   each lone byte decodes to one char; no decoder is ported for it.
const MISSING_TABLES: &[&str] = &["x-JISAutoDetect"];

#[test]
fn single_byte_tables_match_java() {
    let mut missing = Vec::new();
    let mut n = 0;
    for f in lines("table") {
        let Ok(cs) = Charset::for_name(f[0]) else {
            if f[1] != "null" {
                missing.push(f[0]);
            }
            continue;
        };
        let got = table_for(cs).map_or("null".to_string(), |t| {
            t.iter().map(|u| format!("{u:04X}")).collect()
        });
        if f[1] != "null" && got == "null" {
            missing.push(f[0]);
            continue;
        }
        assert_eq!(f[1], got, "{}", f[0]);
        n += 1;
    }
    assert!(n > 100, "{n}");
    assert_eq!(MISSING_TABLES, missing.as_slice());
}
