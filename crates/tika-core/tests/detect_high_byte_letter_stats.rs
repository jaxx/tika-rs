// SPDX-License-Identifier: Apache-2.0

//! Port of `HighByteLetterStatsTest`.

use tika_core::detect::high_byte_letter_stats::{count_cased_high_byte_letters, count_high_bytes};
use tika_core::java::nio::charset::Charset;

fn cs(name: &str) -> Charset {
    Charset::for_name(name).unwrap()
}

// Java: HighByteLetterStatsTest#winBeatsIbm850OnBoxDrawingRange
#[test]
fn win_beats_ibm850_on_box_drawing_range() {
    // 0xC0-0xCF: À-Ï in windows-1252, mostly box drawing in IBM850
    let probe: Vec<u8> = (0xC0..=0xCF).collect();
    let win = count_cased_high_byte_letters(Some(&probe), cs("windows-1252"));
    let ibm = count_cased_high_byte_letters(Some(&probe), cs("IBM850"));
    assert_eq!(16, win, "all of 0xC0-0xCF are letters in windows-1252");
    assert!(
        ibm <= 4,
        "IBM850 maps most of 0xC0-0xCF to box-drawing; was {ibm}"
    );
    assert!(
        win > ibm + 6,
        "decisive letter gap expected; win={win} ibm={ibm}"
    );
}

// Java: HighByteLetterStatsTest#excludesOrdinalIndicators
#[test]
fn excludes_ordinal_indicators() {
    let probe = [0xAA, 0xBA, 0xE9];
    assert_eq!(
        1,
        count_cased_high_byte_letters(Some(&probe), cs("windows-1252")),
        "only é should count; ª and º are ordinal indicators"
    );
}

// Java: HighByteLetterStatsTest#doesNotCountCjkIdeographs
#[test]
fn does_not_count_cjk_ideographs() {
    // "日本語の文章" in Shift_JIS
    let (probe, _, _) = encoding_rs::SHIFT_JIS.encode("日本語の文章");
    assert_eq!(
        0,
        count_cased_high_byte_letters(Some(&probe), cs("Shift_JIS")),
        "ideographs are Lo and must not count as cased letters"
    );
}

// Java: HighByteLetterStatsTest#countHighBytesIsByteCountAtOrAbove0x80
#[test]
fn count_high_bytes_is_byte_count_at_or_above0x80() {
    assert_eq!(3, count_high_bytes(Some(&[0x41, 0x80, 0xFF, 0x20, 0xC3])));
    assert_eq!(0, count_high_bytes(Some(&[])));
    assert_eq!(0, count_high_bytes(None));
}
