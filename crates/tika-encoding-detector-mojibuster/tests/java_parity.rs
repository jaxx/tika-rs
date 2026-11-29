// SPDX-License-Identifier: Apache-2.0

//! The byte-level classes against Tika 4 on JDK 21
//! (`fixtures/java_probe.tsv`, from `tools/mojibuster/MojibusterProbe.java`).

mod common;

use common::*;
use tika_core::detect::high_byte_letter_stats::count_cased_high_byte_letters;
use tika_core::io::TikaInputStream;
use tika_core::java::nio::charset::Charset;
use tika_encoding_detector_mojibuster::cjk_decode_validator::stripped_failure_rate;
use tika_encoding_detector_mojibuster::html_byte_stripper::{strip_tags, strip_tags_and_entities};
use tika_encoding_detector_mojibuster::structural_encoding_rules as rules;
use tika_encoding_detector_mojibuster::{adaptive_probe, evidence_probe};

const PROBE: &str = include_str!("fixtures/java_probe.tsv");

/// Cases where `strippedFailureRate` differs from Java's, all on random
/// bytes (real text matches): the JDK-native CJK charsets (`windows-31j`,
/// `x-windows-949`, `GB18030`) decode with `encoding_rs`, whose tables
/// differ from the JDK's on rare codes (`0x80`, `0xA0`, `0xFD`-`0xFF` in
/// MS932, unassigned pairs; see `java_nio_decoder` in tika-core). The
/// patched charsets (Big5, EUC-JP) match. A new mismatch is a bug.
const CJK_MISMATCHES: usize = 66;

fn lines(kind: &str) -> impl Iterator<Item = Vec<&'static str>> + '_ {
    PROBE
        .lines()
        .filter(move |l| l.split('\t').next() == Some(kind))
        .map(|l| l.split('\t').skip(1).collect())
}

fn b(x: bool) -> &'static str {
    if x { "1" } else { "0" }
}

#[test]
fn html_byte_stripper_matches_java() {
    let mut n = 0;
    for f in lines("strip") {
        let input = unhex(f[0]);
        let mut d1 = vec![0u8; input.len()];
        let mut d2 = vec![0u8; input.len()];
        let both = strip_tags_and_entities(&input, &mut d1);
        let tags = strip_tags(&input, &mut d2);
        let got = [
            hex(&d1[..both.length]),
            both.tag_count.to_string(),
            both.entity_count.to_string(),
            hex(&d2[..tags.length]),
            tags.tag_count.to_string(),
        ];
        assert_eq!(f[1..], got, "input {}", f[0]);
        n += 1;
    }
    assert_eq!(400, n);
}

#[test]
fn structural_rules_match_java() {
    let mut n = 0;
    for f in lines("rules") {
        let input = unhex(f[0]);
        let s = rules::utf8_stats(&input);
        let got = [
            b(rules::check_ascii(&input)).to_string(),
            rules::detect_iso2022(&input).map_or("-".to_string(), |c| c.name().to_string()),
            b(rules::check_hz(&input)).to_string(),
            b(rules::is_ebcdic_likely(Some(&input))).to_string(),
            b(rules::check_ibm424(&input)).to_string(),
            b(rules::check_ibm500(&input)).to_string(),
            b(rules::has_crlf_bytes(&input)).to_string(),
            b(rules::has_c1_bytes(&input)).to_string(),
            b(rules::has_gb18030_four_byte_sequence(&input)).to_string(),
            s.errors().to_string(),
            s.sequences().to_string(),
            b(s.truncated_tail_invalid()).to_string(),
            s.to_result().to_string(),
            b(rules::has_wide_utf8_sequence(&input)).to_string(),
        ];
        assert_eq!(f[1..], got, "input {}", f[0]);
        n += 1;
    }
    assert_eq!(422, n);
}

#[test]
fn cjk_failure_rates_match_java() {
    let mut mismatches = Vec::new();
    let mut n = 0;
    for f in lines("cjk") {
        let cs = Charset::for_name(f[0]).unwrap();
        let input = unhex(f[1]);
        let want: f64 = f[2].parse().unwrap();
        let got = stripped_failure_rate(&input, cs);
        if got != want {
            mismatches.push(format!("{} {}: java {want}, rust {got}", f[0], f[1]));
        }
        n += 1;
    }
    assert_eq!(550, n);
    assert_eq!(
        CJK_MISMATCHES,
        mismatches.len(),
        "{}",
        mismatches.join("\n")
    );
}

#[test]
fn cased_high_byte_letters_match_java() {
    let mut n = 0;
    for f in lines("letters") {
        let cs = Charset::for_name(f[0]).unwrap();
        let got: String = (0x80..=0xFFu8)
            .map(|x| count_cased_high_byte_letters(Some(&[x]), cs).to_string())
            .collect();
        assert_eq!(f[1], got, "{}", f[0]);
        n += 1;
    }
    assert_eq!(28, n);
}

/// The inputs of `EvidenceProbeTest`, named as the probe names them.
fn evidence_inputs() -> Vec<(String, Vec<u8>)> {
    let utf8 = |s: &str| s.as_bytes().to_vec();
    let w1252 = |s: &str| get_bytes(s, "windows-1252");
    let mut v: Vec<(String, Vec<u8>)> = vec![
        (
            "lateUtf8".into(),
            cat(&[
                &ascii(40_000, 1),
                &utf8(&RUSSIAN.repeat(20)),
                &ascii(5_000, 2),
            ]),
        ),
        (
            "afterNewline".into(),
            cat(&[
                &w1252("café "),
                &ascii(40_000, 3),
                &utf8(&RUSSIAN.repeat(20)),
            ]),
        ),
        (
            "decisive".into(),
            cat(&[
                &utf8(&RUSSIAN.repeat(5)),
                &ascii(40_000, 4),
                &w1252("naïve"),
            ]),
        ),
    ];
    for n in [1, 7, 8] {
        let mut o = ascii(40_000, 5);
        for i in 0..n {
            let s = format!("Norrgård {}", String::from_utf8(ascii(400, i)).unwrap());
            o.extend(w1252(&s));
        }
        v.push((format!("sparse{n}"), o));
    }
    for split in 0..4 {
        let text = get_bytes(&dbcs_text(split), "windows-31j");
        let pre = ascii(adaptive_probe::DEFAULT_CONTENT_TARGET - split as usize, 6);
        v.push((format!("dbcs{split}"), cat(&[&pre, &text])));
    }
    let jp = get_bytes(
        &format!("Dear user, {} thanks.\n", JAPANESE.repeat(10)),
        "ISO-2022-JP",
    );
    v.push((
        "iso2022jp".into(),
        cat(&[&ascii(20_000, 7), &jp, &ascii(5_000, 8)]),
    ));
    let jp2 = get_bytes(&JAPANESE.repeat(10), "ISO-2022-JP");
    v.push((
        "iso2022late".into(),
        cat(&[&ascii(20_000, 9), &jp2, &ascii(5_000, 10), &w1252("café")]),
    ));
    v.push((
        "iso2022early".into(),
        cat(&[&jp2, &ascii(20_000, 11), &w1252("café")]),
    ));
    let hz = cat(&[&ascii(20_000, 12), &hz_run(), &ascii(5_000, 13)]);
    v.push(("hzStray".into(), cat(&[&hz, &w1252("café")])));
    v.push(("hz".into(), hz));
    let u7 = cat(&[&ascii(20_000, 14), b"+BB8EQAQ4BDIENQRC-", &ascii(5_000, 15)]);
    v.push(("utf7Stray".into(), cat(&[&u7, &w1252("café")])));
    v.push(("utf7".into(), u7));
    for shift in 0..10 {
        let fake = b"a+b c~d ~~ +0100 ";
        v.push((
            format!("alignHz{shift}"),
            cat(&[
                &ascii(30_000 + shift, 19),
                fake,
                &ascii(3_000, 20),
                b"~{<:WS~}",
                &ascii(3_000, 21),
            ]),
        ));
        v.push((
            format!("alignHigh{shift}"),
            cat(&[
                &ascii(30_000 + shift, 22),
                fake,
                &ascii(3_000, 23),
                &w1252("éèêëàâçô"),
                &ascii(3_000, 24),
            ]),
        ));
    }
    let mut sigs = ascii(20_000, 18);
    for i in 0..3_000 {
        sigs.extend(format!("~{{{}~}}", "ab".repeat(15)).bytes());
        sigs.extend(ascii(100, i));
    }
    v.push(("sigBudget".into(), sigs));
    v.push((
        "ibm424".into(),
        cat(&[
            &get_bytes(&HEBREW.repeat(300), "IBM424"),
            &get_bytes(&LATIN.repeat(3), "IBM424"),
        ]),
    ));
    v.push((
        "ibm420".into(),
        cat(&[
            &get_bytes(&ARABIC.repeat(300), "IBM420"),
            &get_bytes(&LATIN.repeat(3), "IBM420"),
        ]),
    ));
    v.push((
        "probeCached".into(),
        cat(&[&ascii(40_000, 17), &utf8(&RUSSIAN.repeat(20))]),
    ));
    v
}

#[test]
fn evidence_probes_match_java() {
    let inputs = evidence_inputs();
    let mut n = 0;
    for f in lines("evidence") {
        let (_, input) = inputs
            .iter()
            .find(|(name, _)| name == f[0])
            .unwrap_or_else(|| panic!("no input {}", f[0]));
        assert_eq!(f[1], sha256_hex(input), "{}: the input differs", f[0]);
        let ct = adaptive_probe::DEFAULT_CONTENT_TARGET;
        let rc = adaptive_probe::DEFAULT_RAW_CAP;
        let pre =
            adaptive_probe::read(&mut TikaInputStream::from_bytes(input.clone()), ct, rc).unwrap();
        assert_eq!(f[2], sha256_hex(&pre), "{}: the prefix", f[0]);
        let ev =
            evidence_probe::read(&mut TikaInputStream::from_bytes(input.clone()), ct, rc).unwrap();
        assert_eq!(f[3], sha256_hex(&ev), "{}: the evidence probe", f[0]);
        n += 1;
    }
    assert_eq!(41, n);
}
