// SPDX-License-Identifier: Apache-2.0

//! Port of `CjkDecodeValidatorTest`.

mod common;

use common::get_bytes;
use tika_core::java::nio::charset::Charset;
use tika_encoding_detector_mojibuster::cjk_decode_validator::{applies_to, stripped_failure_rate};

fn cs(name: &str) -> Charset {
    Charset::for_name(name).unwrap()
}

// Java: CjkDecodeValidatorTest#realJapaneseFarBelowVetoThreshold
#[test]
fn real_japanese_far_below_veto_threshold() {
    let b = get_bytes(
        "日本語のテスト文章をたくさん書いて高バイトを十分に確保しますこれは本物の日本語です",
        "Shift_JIS",
    );
    let rate = stripped_failure_rate(&b, cs("Shift_JIS"));
    assert!(
        (0.0..0.025).contains(&rate),
        "real JP should be near-zero failure, got {rate}"
    );
}

// Java: CjkDecodeValidatorTest#realKoreanFarBelowVetoThreshold
#[test]
fn real_korean_far_below_veto_threshold() {
    let b = get_bytes(
        "안녕하세요 이것은 진짜 한국어 문장입니다 고바이트를 충분히 확보하기 위해 여러 글자를 적습니다",
        "EUC-KR",
    );
    let rate = stripped_failure_rate(&b, cs("EUC-KR"));
    assert!(
        (0.0..0.025).contains(&rate),
        "real KR should be near-zero failure, got {rate}"
    );
}

// Java: CjkDecodeValidatorTest#mixedLegacyPlusUtf8NotVetoed
#[test]
fn mixed_legacy_plus_utf8_not_vetoed() {
    let mut b = get_bytes(
        "日本語の本文をしっかり書いて高バイトを確保する本物のテキスト",
        "Shift_JIS",
    );
    b.extend_from_slice("これはUTF-8の埋め込みウィジェット".as_bytes());
    let rate = stripped_failure_rate(&b, cs("Shift_JIS"));
    assert!(
        (0.0..0.025).contains(&rate),
        "mixed real CJK should stay low post-strip, got {rate}"
    );
}

// Java: CjkDecodeValidatorTest#garbageHighBytesVetoed
#[test]
fn garbage_high_bytes_vetoed() {
    // 0xFF is no GB18030 lead
    let rate = stripped_failure_rate(&[0xFF; 60], cs("GB18030"));
    assert!(
        rate >= 0.025,
        "garbage high bytes should be vetoed, got {rate}"
    );
}

// Java: CjkDecodeValidatorTest#insufficientHighBytesReturnsMinusOne
#[test]
fn insufficient_high_bytes_returns_minus_one() {
    assert_eq!(
        -1.0,
        stripped_failure_rate(b"mostly ascii with a couple high bytes", cs("GB18030"))
    );
}

// Java: CjkDecodeValidatorTest#pureUtf8ReturnsCjkVeto
#[test]
fn pure_utf8_returns_cjk_veto() {
    let b = concat!(
        "Ovo je čist UTF-8 tekst s hrvatskim slovima: ",
        "čćžšđ ČĆŽŠĐ.  Ponavljamo dovoljno puta da premašimo prag od ",
        "trideset UTF-8 sekvenci: šššššššššš čččččččččč đđđđđđđđđđ."
    )
    .as_bytes();
    for name in ["Shift_JIS", "Big5-HKSCS", "GB18030", "EUC-JP"] {
        let rate = stripped_failure_rate(b, cs(name));
        assert_eq!(
            1.0, rate,
            "pure UTF-8 must return 1.0 (veto) for {name}, got {rate}"
        );
    }
}

// Java: CjkDecodeValidatorTest#appliesToLegacyCjkButNotIso2022OrLatin
#[test]
fn applies_to_legacy_cjk_but_not_iso2022_or_latin() {
    assert!(applies_to("GB18030"));
    assert!(applies_to("Shift_JIS"));
    assert!(applies_to("Big5-HKSCS"));
    assert!(applies_to("x-windows-949"));
    assert!(!applies_to("ISO-2022-JP"));
    assert!(!applies_to("windows-1252"));
}
