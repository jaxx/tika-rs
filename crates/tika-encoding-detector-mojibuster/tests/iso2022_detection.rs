// SPDX-License-Identifier: Apache-2.0

//! Port of `Iso2022DetectionTest`: ISO-2022-JP/KR/CN are 7-bit and
//! escape-based, invisible to the n-gram model; the detector recognizes
//! them structurally in its pure-ASCII branch, and a stray `ESC $` in real
//! ASCII fails the decode-verify.

mod common;

use common::{get_bytes, unhex};
use tika_core::detect::ResultType;
use tika_encoding_detector_mojibuster::MojibusterEncodingDetector;

fn det() -> MojibusterEncodingDetector {
    MojibusterEncodingDetector::new().unwrap()
}

// Java: Iso2022DetectionTest#detectsRealIso2022Jp
#[test]
fn detects_real_iso2022_jp() {
    let b = get_bytes(
        "日本語のテスト文章です。これは ISO-2022-JP でエンコードされた\
         純粋に7ビットの文書です。",
        "ISO-2022-JP",
    );
    let top = det().detect_bytes(&b).remove(0);
    assert_eq!("ISO-2022-JP", top.get_charset().name());
    assert_eq!(ResultType::Structural, top.get_result_type());
}

// Java: Iso2022DetectionTest#detectsRealIso2022Kr
#[test]
fn detects_real_iso2022_kr() {
    // "안녕하세요 이것은 ISO-2022-KR 로 인코딩된 한국어 문서입니다 순수한
    // 7비트 텍스트입니다" as the JDK encodes it (no encoder is ported; from
    // tika-core's tests/fixtures/java_iso2022_decode.tsv)
    let b = unhex(
        "1B2429430E3E483367474F3C3C3F640F200E404C304D403A0F2049534F2D323032322D4B52200E374E0F20\
         0E404E445A357935480F200E475131393E6E0F200E392E3C2D4054344F34590F200E3C783C7647510F2037\
         0E3A71462E0F200E45583D3A462E4054344F3459",
    );
    assert_eq!(
        "ISO-2022-KR",
        det().detect_bytes(&b)[0].get_charset().name()
    );
}

// Java: Iso2022DetectionTest#plainAsciiIsNotIso2022
#[test]
fn plain_ascii_is_not_iso2022() {
    let b = b"Hello world, this is ordinary 7-bit ASCII prose with no escapes.";
    let top = det().detect_bytes(b).remove(0);
    assert_ne!("ISO-2022-JP", top.get_charset().name());
    assert_ne!("ISO-2022-KR", top.get_charset().name());
}

// Java: Iso2022DetectionTest#strayEscapeInAsciiIsNotIso2022
/// A real `ESC $ B` with an empty JIS section in ASCII yields no CJK, so
/// the decode-verify rejects it.
#[test]
fn stray_escape_in_ascii_is_not_iso2022() {
    let mut b = b"terminal log dump: ".to_vec();
    b.extend_from_slice(&[0x1b, b'$', b'B', 0x1b, b'(', b'B']); // enter then exit JIS
    b.extend_from_slice(b"back to ascii output");
    assert_ne!(
        "ISO-2022-JP",
        det().detect_bytes(&b)[0].get_charset().name()
    );
}
