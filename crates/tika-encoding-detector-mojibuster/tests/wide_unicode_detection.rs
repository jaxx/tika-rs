// SPDX-License-Identifier: Apache-2.0

//! Port of `WideUnicodeDetectionTest`: `WideUnicodeDetector`, and what
//! `MojibusterEncodingDetector` makes of wide and near-wide probes.

mod common;

use std::sync::LazyLock;

use common::get_bytes;
use tika_core::java::nio::charset::Charset;
use tika_encoding_detector_mojibuster::wide_unicode_detector::{analyze, detect};
use tika_encoding_detector_mojibuster::{MojibusterEncodingDetector, is_pure_ascii};

static DETECTOR: LazyLock<MojibusterEncodingDetector> =
    LazyLock::new(|| MojibusterEncodingDetector::new().unwrap());

fn top(probe: &[u8]) -> String {
    let results = DETECTOR.detect_bytes(probe);
    assert!(!results.is_empty());
    results[0].get_charset().name().to_string()
}

fn emoji_csv() -> String {
    let emoji = ['😄', '😃', '😀', '😊', '☺', '☹'];
    (0..40)
        .map(|i| {
            format!(
                ",{}, Smiling Face Number {i},0x09,*,*,0,0,\r\n",
                emoji[i % emoji.len()]
            )
        })
        .collect()
}

/// UTF-16LE of `text` with raw code `units` inserted at char index `at`.
fn le(text: &str, at: usize, units: &[u16]) -> Vec<u8> {
    let u: Vec<u16> = text.encode_utf16().collect();
    let mut out: Vec<u16> = u[..at].to_vec();
    out.extend_from_slice(units);
    out.extend_from_slice(&u[at..]);
    out.into_iter().flat_map(u16::to_le_bytes).collect()
}

// Java: WideUnicodeDetectionTest#bitstringWithBinaryHeaderIsNotUtf32
#[test]
fn bitstring_with_binary_header_is_not_utf32() {
    let mut bytes = vec![0u8; 10240];
    bytes[0] = 0x80;
    bytes[1] = 0x37;
    let mut r = common::JavaRandom::new(380107);
    for b in &mut bytes[4..] {
        *b = if r.next_boolean() { b'1' } else { b'0' };
    }
    let wide = analyze(&bytes);
    assert!(wide.invalid_utf32_be);
    assert!(wide.invalid_utf32_le);
    let top = top(&bytes);
    assert!(
        !(top.starts_with("UTF-32") || top.starts_with("UTF-16")),
        "{top}"
    );
    // which Latin label the model picks is seed-dependent; its decode must
    // equal windows-1252's
    let decode = |cs: &str| Charset::for_name(cs).unwrap().decode(&bytes).unwrap();
    assert_eq!(decode("windows-1252"), decode(&top));
}

// Java: WideUnicodeDetectionTest#validUtf32HasNoInvalidFlag
#[test]
fn valid_utf32_has_no_invalid_flag() {
    for charset in ["UTF-32BE", "UTF-32LE"] {
        let wide = analyze(&get_bytes("Grüße, мир, 世界", charset));
        assert_eq!(charset, wide.charset.unwrap().name());
        assert!(!if charset == "UTF-32BE" {
            wide.invalid_utf32_be
        } else {
            wide.invalid_utf32_le
        });
        // longer than any sample window, with a group cut at the probe end
        let longer = get_bytes(&"Grüße, мир, 世界. ".repeat(60), charset);
        assert_eq!(charset, top(&longer[..longer.len() - 2]));
    }
}

// Java: WideUnicodeDetectionTest#arSymbolTableIsNotUtf32
#[test]
fn ar_symbol_table_is_not_utf32() {
    let header = [7u32, 0xcc, 0xcc, 0xcc, 0xcc, 0x6e8, 0x6e8, 0x6e8];
    let names = "alpha_function\0beta_function\0gamma_function\0delta_variable\0\
                 epsilon_function\0zeta_function\0eta_variable\0\0";
    let mut bytes = vec![0u8; header.len() * 4];
    for (i, h) in header.iter().enumerate() {
        bytes[i * 4 + 2] = (h >> 8) as u8;
        bytes[i * 4 + 3] = *h as u8;
    }
    bytes.extend_from_slice(names.as_bytes());
    let wide = analyze(&bytes);
    assert!(wide.invalid_utf32_be);
    assert!(wide.invalid_utf32_le);
    // 128 header ints fill the old 512-byte sample on their own
    let mut big = vec![0u8; 128 * 4];
    for i in 0..128usize {
        big[i * 4 + 2] = (i >> 6) as u8;
        big[i * 4 + 3] = (i * 24) as u8;
    }
    big.extend_from_slice(names.as_bytes());
    assert!(!top(&bytes).starts_with("UTF-32"));
    assert!(analyze(&big).invalid_utf32_be);
    assert!(!top(&big).starts_with("UTF-32"));
}

// Java: WideUnicodeDetectionTest#zeroLedImageIsNotUtf32
#[test]
fn zero_led_image_is_not_utf32() {
    let mut bytes = vec![0u8; 8192];
    let mut r = common::JavaRandom::new(5062);
    for b in &mut bytes[512..] {
        *b = 0x80 | r.next_int(128) as u8;
    }
    let wide = analyze(&bytes);
    assert!(wide.invalid_utf32_be);
    assert!(wide.invalid_utf32_le);
    let top = top(&bytes);
    assert!(
        !(top.starts_with("UTF-32") || top.starts_with("UTF-16")),
        "{top}"
    );
}

// Java: WideUnicodeDetectionTest#nulLedLogIsNotUtf32
#[test]
fn nul_led_log_is_not_utf32() {
    let nuls = vec![0u8; 17412];
    assert_eq!(None, detect(Some(&nuls)));
    assert!(!top(&nuls).starts_with("UTF-32"), "{}", top(&nuls));
    let mut bytes = nuls;
    bytes.extend("1074222328[40404160]: http request [\n".repeat(400).bytes());
    assert!(analyze(&bytes).invalid_utf32_be);
    assert!(!top(&bytes).starts_with("UTF-32"), "{}", top(&bytes));
}

// Java: WideUnicodeDetectionTest#emojiInFirst64BytesNoBom
#[test]
fn emoji_in_first64_bytes_no_bom() {
    for charset in ["UTF-16LE", "UTF-16BE"] {
        let bytes = get_bytes(&emoji_csv(), charset);
        assert_eq!(charset, top(&bytes));
        assert_eq!(charset, top(&bytes[..64]));
    }
}

// Java: WideUnicodeDetectionTest#emojiStraddlingByte512
#[test]
fn emoji_straddling_byte512() {
    for charset in ["UTF-16LE", "UTF-16BE"] {
        let prefix = &"The quick brown fox jumps over the lazy dog. ".repeat(6)[..255];
        let text = format!("{prefix}😀 and the rest of the line, more words follow here.");
        let bytes = get_bytes(&text, charset);
        // high surrogate at bytes 510-511, low at 512-513
        assert_eq!(charset, top(&bytes));
        assert_eq!(charset, top(&bytes[..512]));
    }
}

// Java: WideUnicodeDetectionTest#utf32NeverReportedAsUtf16
#[test]
fn utf32_never_reported_as_utf16() {
    for charset in ["UTF-32LE", "UTF-32BE"] {
        for text in [
            emoji_csv().as_str(),
            "Привет, мир! Hello, world.",
            "日本語のテキスト",
        ] {
            let results = DETECTOR.detect_bytes(&get_bytes(text, charset));
            assert_eq!(charset, results[0].get_charset().name(), "{text}");
            for r in &results {
                assert!(!r.get_charset().name().starts_with("UTF-16"), "{r}");
            }
        }
    }
}

// Java: WideUnicodeDetectionTest#shortNoBomUtf16WithoutNulOrHighBytes
/// No NUL and no byte from 0x80 up: these used to pass as pure ASCII.
/// (Devanagari needs a code unit below U+0920 here: `09 xx` with printable
/// `xx` is TAB + text, which the model abstains on.)
#[test]
fn short_no_bom_utf16_without_nul_or_high_bytes() {
    for (charset, text) in [
        ("UTF-16LE", "สวัสดีครับผม"),
        ("UTF-16BE", "สวัสดีครับผม"),
        ("UTF-16LE", "Приветмир"),
        ("UTF-16BE", "Приветмир"),
        ("UTF-16BE", "किताबपढ़ो"),
    ] {
        let first8: String = text.chars().take(8).collect();
        let bytes = get_bytes(&first8, charset);
        assert_eq!(16, bytes.len());
        assert!(!is_pure_ascii(&bytes));
        assert_eq!(charset, top(&bytes), "{charset} {text}");
    }
}

// Java: WideUnicodeDetectionTest#shortNoBomUtf16LeDevanagari
#[test]
#[ignore = "Java @Disabled: thin signal, 16-byte BOM-less Devanagari UTF-16LE"]
fn short_no_bom_utf16_le_devanagari() {
    let first8: String = "किताबपढ़ो".chars().take(8).collect();
    assert_eq!("UTF-16LE", top(&get_bytes(&first8, "UTF-16LE")));
}

// Java: WideUnicodeDetectionTest#noBomUtf16
#[test]
fn no_bom_utf16() {
    for (charset, text) in [
        (
            "UTF-16LE",
            "This is ordinary English text in UTF-16 without a byte order mark.",
        ),
        (
            "UTF-16BE",
            "This is ordinary English text in UTF-16 without a byte order mark.",
        ),
        (
            "UTF-16LE",
            "中文文本的编码检测测试，没有字节顺序标记。这是第二句话。",
        ),
        (
            "UTF-16BE",
            "中文文本的编码检测测试，没有字节顺序标记。这是第二句话。",
        ),
    ] {
        assert_eq!(charset, top(&get_bytes(text, charset)), "{text}");
    }
}

// Java: WideUnicodeDetectionTest#asciiHtmlIsNotUtf16
#[test]
fn ascii_html_is_not_utf16() {
    let bytes = b"<html><head><title>Test</title></head><body><p>Hello, world. \
                  Plain markup with no high bytes at all.</p></body></html>";
    assert_eq!("windows-1252", top(bytes));
}

// Java: WideUnicodeDetectionTest#scatteredNulsInLatinTextAreNotUtf16
#[test]
fn scattered_nuls_in_latin_text_are_not_utf16() {
    let mut bytes = get_bytes(
        &"Grüße aus München, schöne Grüße und viele Wörter über Straßen. ".repeat(8),
        "windows-1252",
    );
    for i in (37..bytes.len()).step_by(97) {
        bytes[i] = 0;
    }
    assert!(!top(&bytes).starts_with("UTF-16"));
}

// Java: WideUnicodeDetectionTest#asciiWithStrayControlIsWindows1252
/// Text bytes with a stray control decode the same in every
/// ASCII-compatible charset.
#[test]
fn ascii_with_stray_control_is_windows1252() {
    let line = "This is a plain English sentence about nothing in particular.\r\n";
    for control in [0x01u8, 0x08, 0x0B, 0x1A, 0x7F] {
        let mut bytes = line.repeat(3).into_bytes();
        bytes.push(control);
        let results = DETECTOR.detect_bytes(&bytes);
        assert_eq!(1, results.len(), "{control:#x}");
        assert_eq!("windows-1252", results[0].get_charset().name());
    }
}

// Java: WideUnicodeDetectionTest#pureAsciiGate
#[test]
fn pure_ascii_gate() {
    assert!(is_pure_ascii(b"a\tb\nc\x0Cd\re\x1B$B"));
    assert!(!is_pure_ascii(&[b'a', 0x0E, 0x2A]));
    assert!(!is_pure_ascii(&[b'a', 0, b'b']));
    assert!(!is_pure_ascii(&[b'a', 0xE9]));
}

// Java: WideUnicodeDetectionTest#binaryGetsTheFallback
/// Binary: no model candidate, so the chain sees the low-confidence
/// windows-1252 fallback.
#[test]
fn binary_gets_the_fallback() {
    let mut bytes = vec![0u8; 4096];
    common::JavaRandom::new(20261105).next_bytes(&mut bytes);
    let results = DETECTOR.detect_bytes(&bytes);
    assert_eq!(1, results.len());
    assert_eq!("windows-1252", results[0].get_charset().name());
    assert_eq!(0.1, results[0].get_confidence());
}

// Java: WideUnicodeDetectionTest#loneSurrogateDeepInTheProbeIsInvalid
#[test]
fn lone_surrogate_deep_in_the_probe_is_invalid() {
    let prefix = "Full thread dump Java HotSpot(TM) 64-Bit Server VM ".repeat(12);
    assert!(prefix.len() > 512);
    let text = prefix.clone() + "x";
    assert!(analyze(&le(&text, prefix.len(), &[0xD83D])).invalid_utf16_le);
    assert!(!analyze(&le(&text, prefix.len(), &[0xD83D, 0xDE00])).invalid_utf16_le);
}

// Java: WideUnicodeDetectionTest#surrogateCutAtProbeEndIsNotInvalid
#[test]
fn surrogate_cut_at_probe_end_is_not_invalid() {
    assert!(!analyze(&le("abcdefgh", 8, &[0xD83D])).invalid_utf16_le);
    let be = [0, b'a', 0, b'b', 0, b'c', 0, b'd', 0xD8, 0x3D];
    assert!(!analyze(&be).invalid_utf16_be);
    // a high surrogate followed by a non-surrogate is still invalid
    assert!(analyze(&le("abcdefghx", 8, &[0xD83D])).invalid_utf16_le);
}

// Java: WideUnicodeDetectionTest#surrogateStraddlingByte512
#[test]
fn surrogate_straddling_byte512() {
    let prefix = "x".repeat(255);
    assert!(!analyze(&le(&(prefix.clone() + " tail"), 255, &[0xD83D, 0xDE00])).invalid_utf16_le);
    assert!(analyze(&le(&(prefix + "x tail"), 255, &[0xD83D])).invalid_utf16_le);
}
