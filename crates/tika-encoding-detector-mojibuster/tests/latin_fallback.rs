// SPDX-License-Identifier: Apache-2.0

//! Port of `LatinFallbackTest`: the byte-walk decode-equivalence helper and
//! `MojibusterEncodingDetector`'s Latin-sibling fallback.

use tika_core::detect::{EncodingResult, ResultType};
use tika_core::java::nio::charset::Charset;
use tika_encoding_detector_mojibuster::apply_latin_sibling_fallback;
use tika_encoding_detector_mojibuster::decode_equivalence::byte_identical_on_probe;

fn cs(name: &str) -> Charset {
    Charset::for_name(name).unwrap()
}

/// `s.getBytes(ISO_8859_1)`.
fn latin1(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| u8::try_from(u32::from(c)).unwrap())
        .collect()
}

// Java: LatinFallbackTest#vcardSingleUmlautIsByteIdenticalUnderLatin1252And1257
#[test]
fn vcard_single_umlaut_is_byte_identical_under_latin1252_and1257() {
    let probe = latin1("BEGIN:VCARD\r\nN:M\u{FC}ller\r\nFN:Hans M\u{FC}ller\r\nEND:VCARD\r\n");
    assert!(
        byte_identical_on_probe(&probe, cs("windows-1257"), cs("windows-1252")),
        "German vCard bytes should decode identically under 1257 and 1252"
    );
}

// Java: LatinFallbackTest#ibm852DiffersFrom1252OnUmlaut
#[test]
fn ibm852_differs_from1252_on_umlaut() {
    // 0xFC is 'ü' in windows-1252 and 'Ř' in IBM852
    let probe = [b'M', 0xFC, b'l', b'l', b'e', b'r'];
    assert!(
        !byte_identical_on_probe(&probe, cs("IBM852"), cs("windows-1252")),
        "IBM852 'Ř' must not be byte-identical to 1252 'ü'"
    );
}

// Java: LatinFallbackTest#pureAsciiIsByteIdenticalAcrossAllLatinFamily
#[test]
fn pure_ascii_is_byte_identical_across_all_latin_family() {
    let probe = b"Hello, world!  No accents here at all.\r\n";
    let w1252 = cs("windows-1252");
    assert!(byte_identical_on_probe(probe, cs("windows-1257"), w1252));
    assert!(byte_identical_on_probe(probe, cs("windows-1250"), w1252));
    assert!(byte_identical_on_probe(probe, cs("x-MacRoman"), w1252));
}

// Java: LatinFallbackTest#win1257EuroSignDiffersFrom1252
#[test]
fn win1257_euro_sign_differs_from1252() {
    // 0xB8: 1257 'ø', 1252 '¸'
    let probe = [b't', b'e', b's', b't', 0xB8];
    assert!(
        !byte_identical_on_probe(&probe, cs("windows-1257"), cs("windows-1252")),
        "0xB8 differs between 1257 and 1252 — must not byte-match"
    );
}

// Java: LatinFallbackTest#sameCharsetIsAlwaysEquivalent
#[test]
fn same_charset_is_always_equivalent() {
    let probe = latin1("anything at all \u{E4}\u{F6}\u{FC}");
    assert!(byte_identical_on_probe(
        &probe,
        cs("windows-1252"),
        cs("windows-1252")
    ));
}

// Java: LatinFallbackTest#emptyProbeIsEquivalentEverywhere
#[test]
fn empty_probe_is_equivalent_everywhere() {
    assert!(byte_identical_on_probe(
        &[],
        cs("windows-1257"),
        cs("windows-1252")
    ));
    assert!(byte_identical_on_probe(
        &[],
        cs("IBM852"),
        cs("windows-1252")
    ));
}

// Java: LatinFallbackTest#multiByteCharsetsNeverLookByteIdentical
#[test]
fn multi_byte_charsets_never_look_byte_identical() {
    // a lone high byte decodes to one U+FFFD under UTF-8 and UTF-16 as well
    let probe = [b'a', 0x81];
    let w1252 = cs("windows-1252");
    assert!(!byte_identical_on_probe(&probe, cs("UTF-8"), w1252));
    assert!(!byte_identical_on_probe(&probe, cs("UTF-16LE"), w1252));
    assert!(!byte_identical_on_probe(&probe, cs("GB18030"), w1252));
}

// Java: LatinFallbackTest#identicalDecodeSiblingIsRelabeledWindows1252
#[test]
fn identical_decode_sibling_is_relabeled_windows1252() {
    let (win1254, win1252) = (cs("windows-1254"), cs("windows-1252"));
    let statistical = |c: Charset, conf: f32| {
        EncodingResult::with_type(c, conf, Some(c.name()), ResultType::Statistical)
    };
    let english = latin1("The café on the corner opens at nine.");
    let ranked = vec![statistical(win1254, 1.0), statistical(win1252, 0.4)];
    let out = apply_latin_sibling_fallback(&english, ranked.clone());
    assert_eq!(win1252, out[0].get_charset());
    assert_eq!(1.0, out[0].get_confidence());
    assert_eq!(2, out.len());
    // 0xF0 is ğ in windows-1254 and ð in windows-1252: a real
    // Turkish byte keeps its label
    let turkish = [b'D', b'o', 0xF0, b'u'];
    assert_eq!(
        win1254,
        apply_latin_sibling_fallback(&turkish, ranked)[0].get_charset()
    );
    let cjk = vec![statistical(cs("GB18030"), 1.0)];
    assert_eq!(
        "GB18030",
        apply_latin_sibling_fallback(&english, cjk)[0]
            .get_charset()
            .name()
    );
}
