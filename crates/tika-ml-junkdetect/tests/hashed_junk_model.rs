// SPDX-License-Identifier: Apache-2.0

//! Port of `HashedJunkModelTest`: golden vectors, normalization, the heads'
//! contract and the loader, on a deterministic test model.

mod common;

use std::io::{Read, Write};

use common::{JavaRandom, LOG2, sha256_hex, test_model};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use tika_core::java::lang::UnicodeScript;
use tika_ml_junkdetect::hashed_junk_model::{HashedJunkModel, feature_buckets, normalize};

// computed once in Java; the scorer matched the research prototype to 3e-8
const GOLDEN_COMPARE: f64 = 2.1699999514967203;
const GOLDEN_PAIR_LOGIT: f64 = 0.21699999514967203;
const GOLDEN_POINT: f64 = -0.6989380486507332;
const GOLDEN_PAYLOAD_SHA256: &str =
    "a32efad795536285571d02fa3a4550665bb52c4c9fa34a8f83f2754e0b47f97f";

fn script(name: &str) -> UnicodeScript {
    UnicodeScript::value_of(name).unwrap()
}

fn random_text(r: &mut JavaRandom) -> String {
    const POOL: [char; 12] = [
        'a', 'b', 'é', 'ß', ' ', '1', 'Ж', 'λ', '中', '\u{FFFD}', '\u{AD}', 'Ａ',
    ];
    let mut sb = String::new();
    for _ in 0..r.next_int(40) {
        sb.push(POOL[r.next_usize(POOL.len())]);
    }
    sb
}

fn gunzip(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    GzDecoder::new(b).read_to_end(&mut out).unwrap();
    out
}

fn written(m: &HashedJunkModel) -> Vec<u8> {
    let mut out = Vec::new();
    m.write(&mut out).unwrap();
    out
}

// Java: HashedJunkModelTest#bucketsArePinned
#[test]
fn buckets_are_pinned() {
    // any change to normalization, folding or hashing changes these
    assert_eq!(
        vec![
            7137, 9493, 14860, 22940, 26304, 30247, 30619, 35412, 38620, 40147, 52516, 60873
        ],
        test_model().buckets("Ab 1")
    );
}

// Java: HashedJunkModelTest#scoresArePinned
#[test]
fn scores_are_pinned() {
    let m = test_model();
    let (a, b) = ("Άρθρα για την Ελλάδα", "¶ρθρα για την Ελλάδα");
    assert!((GOLDEN_COMPARE - m.compare(a, b)).abs() <= 1e-9);
    assert!((GOLDEN_PAIR_LOGIT - m.pairwise_logit(a, b)).abs() <= 1e-9);
    let point = m
        .score("Le ministère a été créé à Paris en 1998.")
        .get_logit();
    assert!((GOLDEN_POINT - point).abs() <= 1e-9, "{point}");
}

// Java: HashedJunkModelTest#formatBytesArePinned
#[test]
fn format_bytes_are_pinned() {
    let payload = gunzip(&written(&test_model()));
    assert_eq!(GOLDEN_PAYLOAD_SHA256, sha256_hex(&payload));
}

// Java: HashedJunkModelTest#normalizeFoldsWidthFormsAndSoftHyphens
#[test]
fn normalize_folds_width_forms_and_soft_hyphens() {
    assert_eq!("ABC!~", normalize("ＡＢＣ！～"));
    assert_eq!("ガ", normalize("ｶﾞ"));
    assert_eq!("einzigartig", normalize("ein\u{AD}zig\u{AD}ar\u{AD}tig"));
    assert_eq!("￥100", normalize("￥100"));
    assert_eq!("½ Ⅱ", normalize("½ Ⅱ"));
    assert_eq!("é", normalize("e\u{AD}\u{301}"));
}

// Java: HashedJunkModelTest#normalizeIsIdempotent
/// Java's pool holds a lone surrogate (0xD800), which a Rust string cannot;
/// U+FFFD stands in (what the ported decoders produce for one).
#[test]
fn normalize_is_idempotent() {
    let mut r = JavaRandom::new(11);
    let pool = [
        'a', 'e', ' ', '\u{301}', '\u{AD}', 'Ａ', 'ｶ', 'ﾞ', 'ﾡ', '￥', 'ᄀ', 'ᅡ', 'カ', '゙', '😀',
        '\u{FFFD}',
    ];
    for t in 0..2000 {
        let mut sb = String::new();
        for _ in 0..r.next_int(12) {
            sb.push(pool[r.next_usize(pool.len())]);
        }
        let once = normalize(&sb);
        assert_eq!(once, normalize(&once), "seed 11, case {t}");
    }
}

// Java: HashedJunkModelTest#staticFeaturesAreTheModelsFeatures
#[test]
fn static_features_are_the_models_features() {
    let m = test_model();
    let mut r = JavaRandom::new(11);
    for _ in 0..200 {
        let t = random_text(&mut r);
        assert_eq!(m.buckets(&t), feature_buckets(&t, LOG2, 3).unwrap(), "{t}");
    }
    assert!(feature_buckets("a", 15, 3).is_err());
    assert!(feature_buckets("a", LOG2, 5).is_err());
}

// Java: HashedJunkModelTest#compareIsTheDifferenceOfPairValues
#[test]
fn compare_is_the_difference_of_pair_values() {
    let m = test_model();
    let mut r = JavaRandom::new(12);
    for _ in 0..200 {
        let a = random_text(&mut r);
        let b = random_text(&mut r);
        assert!((m.compare(&a, &b) - (m.pair_value(&a) - m.pair_value(&b))).abs() <= 1e-9);
        // the logit is the comparison averaged over the n-grams the two
        // texts don't share
        let diff = m.pairwise_difference(&a, &b);
        assert!((m.compare(&a, &b) - m.pairwise_logit(&a, &b) * diff as f64).abs() <= 1e-6);
        assert_eq!(diff, m.pairwise_difference(&b, &a));
    }
    assert_eq!(0, m.pairwise_difference("same text", "same text"));
    // one changed character: 1-3-grams through it on each side
    assert_eq!(
        12,
        m.pairwise_difference("Preis 5 \u{20ac} pro", "Preis 5 \u{a4} pro")
    );
}

// Java: HashedJunkModelTest#pairwiseDifferenceMatchesASortedMerge
#[test]
fn pairwise_difference_matches_a_sorted_merge() {
    let m = test_model();
    let mut r = JavaRandom::new(13);
    for _ in 0..300 {
        let a = random_text(&mut r);
        let b = if r.next_int(4) == 0 {
            a.clone() + &random_text(&mut r)
        } else {
            random_text(&mut r)
        };
        let (x, y) = (m.buckets(&a), m.buckets(&b));
        let (mut l1, mut p, mut q) = (0i64, 0, 0);
        while p < x.len() || q < y.len() {
            let bucket = x
                .get(p)
                .copied()
                .unwrap_or(u32::MAX)
                .min(y.get(q).copied().unwrap_or(u32::MAX));
            let mut d = 0i64;
            while p < x.len() && x[p] == bucket {
                d += 1;
                p += 1;
            }
            while q < y.len() && y[q] == bucket {
                d -= 1;
                q += 1;
            }
            l1 += d.abs();
        }
        assert_eq!(l1, m.pairwise_difference(&a, &b), "{a} | {b}");
        let expected = if l1 == 0 {
            0.0
        } else {
            m.compare(&a, &b) / l1 as f64
        };
        assert!((expected - m.pairwise_logit(&a, &b)).abs() <= 1e-9);
    }
    // a long text after short ones (Java: reuses and grows the per-thread
    // table)
    let mut big = String::new();
    for _ in 0..5000 {
        big.push_str(&random_text(&mut r));
        big.push(' ');
    }
    assert_eq!(0, m.pairwise_difference(&big, &big));
}

// Java: HashedJunkModelTest#compareIsAntisymmetricAndZeroOnIdentity
#[test]
fn compare_is_antisymmetric_and_zero_on_identity() {
    let m = test_model();
    let mut r = JavaRandom::new(7);
    for t in 0..500 {
        let a = random_text(&mut r);
        let b = random_text(&mut r);
        assert_eq!(m.compare(&a, &b), -m.compare(&b, &a), "seed 7, case {t}");
        assert!(
            (m.pairwise_logit(&a, &b) + m.pairwise_logit(&b, &a)).abs() <= 1e-12,
            "seed 7, case {t}"
        );
        assert_eq!(0.0, m.compare(&a, &a));
        assert_eq!(0.0, m.pairwise_logit(&a, &a));
    }
}

// Java: HashedJunkModelTest#coverageIsZeroForUnmodeledScriptAndNaNWithoutLetters
#[test]
fn coverage_is_zero_for_unmodeled_script_and_nan_without_letters() {
    let m = test_model();
    let cyr = m.score("Привет, как дела у вас сегодня");
    assert_eq!(0.0, cyr.get_coverage());
    assert_eq!(Some(script("CYRILLIC")), cyr.get_dominant_script());
    let none = m.score("12 34 !! ?? 56");
    assert!(none.get_coverage().is_nan());
    assert_eq!(None, none.get_dominant_script());
    assert_eq!(1.0, m.score("Ελλάδα and Greece").get_coverage());
}

// Java: HashedJunkModelTest#windowStatsAreNaNWithoutAQualifyingWindow
#[test]
fn window_stats_are_nan_without_a_qualifying_window() {
    let s = test_model().score("short text");
    assert!(s.get_window_min().is_nan());
    assert!(s.get_window_frac_below0().is_nan());
}

// Java: HashedJunkModelTest#scoresAreFiniteForOddInput
/// Java's lone surrogates (`\uD800`, `\uDC00x\uD800`) are U+FFFD here.
#[test]
fn scores_are_finite_for_odd_input() {
    let m = test_model();
    for text in [
        "",
        " ",
        "\u{FFFD}",
        "\u{FFFD}x\u{FFFD}",
        "\u{F0000}",
        "\u{0}\u{1}\u{85}\u{FFFD}",
        "\u{FEFF}",
    ] {
        assert!(m.score(text).get_logit().is_finite(), "{text:?}");
        assert!(m.compare(text, "x").is_finite());
        assert!(m.pairwise_logit(text, "x").is_finite());
    }
}

// Java: HashedJunkModelTest#scoresAreFiniteForLargeInput
/// Java appends surrogate code points as lone (or accidentally paired)
/// units; here they are U+FFFD. Length counts UTF-16 units, as in Java.
#[test]
fn scores_are_finite_for_large_input() {
    let mut r = JavaRandom::new(3);
    let mut sb = String::new();
    let mut units = 0;
    while units < 1 << 20 {
        let c = char::from_u32(r.next_int(0x30000) as u32).unwrap_or('\u{FFFD}');
        units += c.len_utf16();
        sb.push(c);
    }
    assert!(test_model().score(&sb).get_logit().is_finite());
}

// Java: HashedJunkModelTest#roundTrip
#[test]
fn round_trip() {
    let m = test_model();
    let bytes = written(&m);
    let back = HashedJunkModel::load(bytes.as_slice()).unwrap();
    let a = "Ünïcödé text, 123";
    let b = "Ãœnã¯cã¶dã© text, 123";
    assert_eq!(m.compare(a, b), back.compare(a, b));
    assert_eq!(m.score(a).get_logit(), back.score(a).get_logit());
    assert_eq!(m.get_defer_threshold(), back.get_defer_threshold());
    assert_eq!(m.get_trained_scripts(), back.get_trained_scripts());
    assert_eq!(gunzip(&bytes), gunzip(&written(&back)));
}

/// `Raw`: writes the format field by field so each can be corrupted
/// independently.
struct Raw {
    magic: &'static str,
    version: u8,
    log2: u8,
    max_n: u8,
    pair_scale: f32,
    defer: f32,
    point_scale: f32,
    bias: f32,
    script_count: i32,
    script: &'static str,
    trailing: bool,
    truncate: usize,
}

impl Default for Raw {
    fn default() -> Self {
        Raw {
            magic: "JUNKHNG1",
            version: 1,
            log2: LOG2 as u8,
            max_n: 3,
            pair_scale: 1.0,
            defer: 0.5,
            point_scale: 1.0,
            bias: 0.0,
            script_count: 1,
            script: "LATIN",
            trailing: false,
            truncate: 0,
        }
    }
}

impl Raw {
    fn bytes(&self) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(self.magic.as_bytes());
        p.extend_from_slice(&[self.version, self.log2, self.max_n]);
        let size = if self.log2 <= 24 { 1 << self.log2 } else { 0 };
        p.extend_from_slice(&self.pair_scale.to_be_bytes());
        p.extend(std::iter::repeat_n(0u8, size));
        p.extend_from_slice(&self.defer.to_be_bytes());
        p.extend_from_slice(&self.point_scale.to_be_bytes());
        p.extend_from_slice(&self.bias.to_be_bytes());
        p.extend(std::iter::repeat_n(0u8, size));
        p.extend_from_slice(&self.script_count.to_be_bytes());
        if self.script_count == 1 {
            p.extend_from_slice(&(self.script.len() as u16).to_be_bytes());
            p.extend_from_slice(self.script.as_bytes());
        }
        if self.trailing {
            p.push(0);
        }
        p.truncate(p.len() - self.truncate);
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(&p).unwrap();
        gz.finish().unwrap()
    }
}

// Java: HashedJunkModelTest#loaderAcceptsTheRawWriter
#[test]
fn loader_accepts_the_raw_writer() {
    HashedJunkModel::load(Raw::default().bytes().as_slice()).unwrap();
}

fn assert_rejected(corruption: impl FnOnce(&mut Raw)) {
    let mut raw = Raw::default();
    corruption(&mut raw);
    assert!(HashedJunkModel::load(raw.bytes().as_slice()).is_err());
}

// Java: HashedJunkModelTest#loaderRejectsBadFields
#[test]
fn loader_rejects_bad_fields() {
    assert_rejected(|r| r.magic = "JUNKHNG0");
    assert_rejected(|r| r.version = 2);
    assert_rejected(|r| r.log2 = 15);
    assert_rejected(|r| r.log2 = 25);
    assert_rejected(|r| r.max_n = 0);
    assert_rejected(|r| r.max_n = 5);
    assert_rejected(|r| r.pair_scale = 0.0);
    assert_rejected(|r| r.pair_scale = f32::NAN);
    assert_rejected(|r| r.point_scale = f32::INFINITY);
    assert_rejected(|r| r.defer = -0.1);
    assert_rejected(|r| r.defer = f32::NAN);
    assert_rejected(|r| r.bias = f32::NAN);
    assert_rejected(|r| r.script_count = -1);
    assert_rejected(|r| r.script_count = 100_000);
    assert_rejected(|r| r.script = "NOT_A_SCRIPT");
    assert_rejected(|r| r.trailing = true);
    assert_rejected(|r| r.truncate = 1);
    assert_rejected(|r| r.truncate = 5000);
}

// Java: HashedJunkModelTest#createRejectsWrongArrayLength
#[test]
fn create_rejects_wrong_array_length() {
    let full = vec![0i8; 1 << LOG2];
    assert!(HashedJunkModel::create(LOG2, 3, 1.0, &[0; 10], 0.0, 1.0, 0.0, &full, []).is_err());
    assert!(HashedJunkModel::create(LOG2, 9, 1.0, &full, 0.0, 1.0, 0.0, &full, []).is_err());
}
