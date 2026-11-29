// SPDX-License-Identifier: Apache-2.0

//! Port of `WideUnicodeDetectionTest`, the parts on `WideUnicodeDetector`
//! alone. The tests that run `MojibusterEncodingDetector` (and the
//! `top(...)` checks of the ones here) wait for that class.

mod common;

use common::get_bytes;
use tika_encoding_detector_mojibuster::wide_unicode_detector::{analyze, detect};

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
    // the detector's top pick: with Mojibuster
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
        // the detector on a longer probe with a cut group: with Mojibuster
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
    assert!(analyze(&big).invalid_utf32_be);
    // the detector's top picks: with Mojibuster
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
}

// Java: WideUnicodeDetectionTest#nulLedLogIsNotUtf32
#[test]
fn nul_led_log_is_not_utf32() {
    let nuls = vec![0u8; 17412];
    assert_eq!(None, detect(Some(&nuls)));
    let mut bytes = nuls;
    bytes.extend("1074222328[40404160]: http request [\n".repeat(400).bytes());
    assert!(analyze(&bytes).invalid_utf32_be);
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
