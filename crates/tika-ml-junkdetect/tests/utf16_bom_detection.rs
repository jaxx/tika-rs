// SPDX-License-Identifier: Apache-2.0

//! Port of `Utf16BomDetectionTest`: UTF-16 Latin text with emoji, with and
//! without a BOM.

mod common;

use common::{detect_default, get_bytes};

const EMOJI: [char; 6] = ['😄', '😃', '😀', '😊', '☺', '☹'];

fn text() -> String {
    (0..40)
        .map(|i| {
            format!(
                ",{}, Smiling Face Number {i},0x09,*,*,0,0,\r\n",
                EMOJI[i % EMOJI.len()]
            )
        })
        .collect()
}

// Java: Utf16BomDetectionTest#bomUtf16WithEmoji
#[test]
fn bom_utf16_with_emoji() {
    for charset in ["UTF-16LE", "UTF-16BE"] {
        let bytes = get_bytes(&format!("\u{FEFF}{}", text()), charset);
        let results = detect_default(&bytes);
        assert!(!results.is_empty());
        assert_eq!(charset, results[0].get_decode_as().name());
    }
}

// Java: Utf16BomDetectionTest#noBomUtf16WithEmoji
/// TIKA-5048.
#[test]
fn no_bom_utf16_with_emoji() {
    for charset in ["UTF-16LE", "UTF-16BE"] {
        let results = detect_default(&get_bytes(&text(), charset));
        assert!(!results.is_empty());
        assert_eq!(charset, results[0].get_decode_as().name());
    }
}
