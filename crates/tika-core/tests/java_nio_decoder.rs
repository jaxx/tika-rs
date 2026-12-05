// SPDX-License-Identifier: Apache-2.0

//! Not a Java test: `new String(bytes, charset)` against JDK 21
//! (`fixtures/charset/jdk_decode.tsv`, from
//! `tools/charsets/DecodeProbe.java`), and the single-byte tables against
//! their own source.

use tika_core::java::nio::charset::Charset;

fn hex_bytes(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn utf16_hex(s: &str) -> String {
    s.encode_utf16().map(|u| format!("{u:04X}")).collect()
}

/// Decodes that differ from the JDK, by charset and input: the multi-byte
/// charsets decode with `encoding_rs` (WHATWG), and a lone surrogate from
/// UTF-32 is U+FFFD. A pair that starts matching must be removed.
const PENDING: &[(&str, &str)] = &[("UTF-32", "0000D800"), ("UTF-32BE", "0000D800")];

#[test]
fn decodes_as_the_jdk() {
    let fixture = include_str!("fixtures/charset/jdk_decode.tsv");
    let mut mismatches = Vec::new();
    let mut multi_byte = Vec::new();
    for line in fixture.lines().filter(|l| !l.starts_with('#')) {
        let mut f = line.split('\t');
        let (name, input, want) = (f.next().unwrap(), f.next().unwrap(), f.next().unwrap_or(""));
        let cs = Charset::for_name(name).unwrap();
        let got = utf16_hex(&cs.decode(&hex_bytes(input)).unwrap());
        let key = (name, input);
        let is_whatwg = !matches!(
            name,
            "UTF-8"
                | "UTF-16"
                | "UTF-16BE"
                | "UTF-16LE"
                | "UTF-32"
                | "UTF-32BE"
                | "UTF-32LE"
                | "US-ASCII"
                | "ISO-8859-1"
                | "windows-1252"
                | "IBM500"
                | "IBM420"
        );
        if got != want {
            if is_whatwg {
                multi_byte.push(format!("{name} {input}: jdk {want} rust {got}"));
            } else if !PENDING.contains(&key) {
                mismatches.push(format!("{name} {input}: jdk {want} rust {got}"));
            }
        } else {
            assert!(!PENDING.contains(&key), "{key:?} matches now: remove it");
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
    // the encoding_rs charsets: report, the count is the ratchet
    eprintln!("{}", multi_byte.join("\n"));
    assert!(
        multi_byte.len() <= MULTI_BYTE_MISMATCHES,
        "{} multi-byte mismatches (was {MULTI_BYTE_MISMATCHES})",
        multi_byte.len()
    );
}

/// How many probe decodes in the `encoding_rs` charsets differ from the
/// JDK's; lower it when it drops.
const MULTI_BYTE_MISMATCHES: usize = 148;

#[test]
fn streaming_matches_one_shot() {
    // every split of every input gives the one-shot decode
    let fixture = include_str!("fixtures/charset/jdk_decode.tsv");
    for line in fixture.lines().filter(|l| !l.starts_with('#')) {
        let mut f = line.split('\t');
        let (name, input) = (f.next().unwrap(), f.next().unwrap());
        let cs = Charset::for_name(name).unwrap();
        let bytes = hex_bytes(input);
        let whole = cs.decode(&bytes).unwrap();
        for split in 0..=bytes.len() {
            let mut d = cs.new_decoder().unwrap();
            let mut out = String::new();
            d.decode(&bytes[..split], false, &mut out);
            d.decode(&bytes[split..], true, &mut out);
            assert_eq!(whole, out, "{name} {input} split at {split}");
        }
    }
}

#[test]
fn strict_decoding_reports() {
    let utf8 = Charset::for_name("UTF-8").unwrap();
    let mut out = String::new();
    assert!(
        utf8.new_decoder()
            .unwrap()
            .decode_strict(b"caf\xc3\xa9", true, &mut out)
            .is_ok()
    );
    assert_eq!("café", out);
    // cut off by the end of the input: an error only at the end
    assert!(
        utf8.new_decoder()
            .unwrap()
            .decode_strict(b"ab\xe2", false, &mut String::new())
            .is_ok()
    );
    assert!(
        utf8.new_decoder()
            .unwrap()
            .decode_strict(b"ab\xe2", true, &mut String::new())
            .is_err()
    );
    assert!(
        utf8.new_decoder()
            .unwrap()
            .decode_strict(b"caf\xe9", true, &mut String::new())
            .is_err()
    );
    let ascii = Charset::for_name("US-ASCII").unwrap();
    assert!(
        ascii
            .new_decoder()
            .unwrap()
            .decode_strict(b"\x80", true, &mut String::new())
            .is_err()
    );
}

#[test]
fn patched_charsets_are_not_found_by_name() {
    let big5 = Charset::patched("x-Big5-HKSCS-WHATWG").unwrap();
    assert!(big5.is_patched());
    assert_eq!("Big5-HKSCS", big5.jdk_charset().name());
    assert!(Charset::for_name("x-Big5-HKSCS-WHATWG").is_err());
    assert!(Charset::available_charsets().all(|c| !c.is_patched()));
    // A3E1 is the euro sign to browsers
    assert_eq!("\u{20ac}", big5.decode(&[0xa3, 0xe1]).unwrap());
}

/// `String.getBytes(charset)`: the Unicode encodings with Java's BOM
/// rules, the single-byte charsets with `?` for what they cannot map.
#[test]
fn get_bytes() {
    let enc = |name: &str, s: &str| Charset::for_name(name).unwrap().encode(s);
    assert_eq!(Some(b"\xC3\xA9".to_vec()), enc("UTF-8", "é"));
    assert_eq!(Some(vec![0xFE, 0xFF, 0, b'a']), enc("UTF-16", "a"));
    assert_eq!(Some(vec![b'a', 0]), enc("UTF-16LE", "a"));
    assert_eq!(Some(vec![0, 0, 0, b'a']), enc("UTF-32", "a"));
    assert_eq!(Some(b"caf\xE9?".to_vec()), enc("ISO-8859-1", "café€"));
    assert_eq!(Some(b"\x80?".to_vec()), enc("windows-1252", "€\u{1F600}"));
    assert_eq!(Some(b"a?".to_vec()), enc("US-ASCII", "aé"));
    assert_eq!(None, enc("Shift_JIS", "a"));
}

/// `decoder.replaceWith("?")` (commons-compress decodes zip entry names
/// this way): each malformed sequence, split as the JDK splits it, becomes
/// the replacement.
#[test]
fn replace_with_replaces_malformed_input() {
    let charset = Charset::for_name("UTF-8").unwrap();
    let decode = |bytes: &[u8]| {
        let mut decoder = charset.new_decoder().unwrap().replace_with("?");
        let mut out = String::new();
        decoder.decode(bytes, true, &mut out);
        out
    };
    assert_eq!("a?b", decode(b"a\xffb"));
    // a lead byte without its continuation: only the lead is malformed
    assert_eq!("?(", decode(b"\xc3\x28"));
    assert_eq!("\u{e9}", decode(b"\xc3\xa9"));
}
