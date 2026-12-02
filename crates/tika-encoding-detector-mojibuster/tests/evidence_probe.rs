// SPDX-License-Identifier: Apache-2.0

//! Port of `EvidenceProbeTest`. The probe bytes are also checked against
//! Java in `java_parity`.

mod common;

use common::*;
use std::sync::{Arc, LazyLock, Mutex};

use tika_core::detect::{EncodingDetector, EncodingDetectorContext, SharedEncodingDetectorContext};
use tika_core::io::TikaInputStream;
use tika_core::java::io::ByteArrayInputStream;
use tika_core::java::nio::charset::Charset;
use tika_core::metadata::Metadata;
use tika_core::parser::ParseContext;
use tika_encoding_detector_mojibuster::MojibusterEncodingDetector;
use tika_encoding_detector_mojibuster::adaptive_probe::{
    DEFAULT_CONTENT_TARGET as CT, DEFAULT_RAW_CAP as RC,
};
use tika_encoding_detector_mojibuster::{adaptive_probe, evidence_probe};

fn prefix(b: &[u8]) -> Vec<u8> {
    adaptive_probe::read(&mut TikaInputStream::from_bytes(b.to_vec()), CT, RC).unwrap()
}

fn evidence(b: &[u8]) -> Vec<u8> {
    evidence_probe::read(&mut TikaInputStream::from_bytes(b.to_vec()), CT, RC).unwrap()
}

static DET: LazyLock<MojibusterEncodingDetector> =
    LazyLock::new(|| MojibusterEncodingDetector::new().unwrap());

/// The top charset of the stream path, with a probe cache in the context.
fn detect(b: &[u8]) -> String {
    let mut pc = ParseContext::new();
    pc.set::<SharedEncodingDetectorContext>(Some(Mutex::new(EncodingDetectorContext::new())));
    let mut tis = TikaInputStream::from_bytes(b.to_vec());
    DET.detect(Some(&mut tis), &mut Metadata::new(), &mut pc)
        .unwrap()[0]
        .get_charset()
        .name()
        .to_string()
}

fn high_bytes(b: &[u8]) -> usize {
    b.iter().filter(|&&x| x >= 0x80).count()
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

fn index_of(b: &[u8], n: &[u8]) -> usize {
    b.windows(n.len()).position(|w| w == n).unwrap()
}

fn last_index_of(b: &[u8], n: &[u8]) -> usize {
    b.windows(n.len()).rposition(|w| w == n).unwrap()
}

fn utf8(s: &str) -> Vec<u8> {
    s.as_bytes().to_vec()
}

fn w1252(s: &str) -> Vec<u8> {
    get_bytes(s, "windows-1252")
}

// Java: EvidenceProbeTest#lateUtf8IsFoundPastAnAsciiPrefix
#[test]
fn late_utf8_is_found_past_an_ascii_prefix() {
    let b = cat(&[
        &ascii(40_000, 1),
        &utf8(&RUSSIAN.repeat(20)),
        &ascii(5_000, 2),
    ]);
    let pre = prefix(&b);
    assert_eq!(0, high_bytes(&pre));
    assert_eq!(
        "windows-1252",
        DET.detect_bytes(&pre)[0].get_charset().name()
    );
    let p = evidence(&b);
    assert_eq!(pre, p[..pre.len()]);
    assert!(p.len() < pre.len() + 2_000, "probe length {}", p.len());
    assert_eq!("UTF-8", detect(&b));
}

// Java: EvidenceProbeTest#evidenceFollowsThePrefixAfterANewline
#[test]
fn evidence_follows_the_prefix_after_a_newline() {
    let b = cat(&[
        &w1252("café "),
        &ascii(40_000, 3),
        &utf8(&RUSSIAN.repeat(20)),
    ]);
    let pre = prefix(&b);
    let p = evidence(&b);
    assert!(p.len() > pre.len());
    assert_eq!(pre, p[..pre.len()]);
    assert_eq!(b'\n', p[pre.len()]);
}

// Java: EvidenceProbeTest#decisivePrefixIsUnchanged
#[test]
fn decisive_prefix_is_unchanged() {
    let b = cat(&[
        &utf8(&RUSSIAN.repeat(5)),
        &ascii(40_000, 4),
        &w1252("naïve"),
    ]);
    assert_eq!(prefix(&b), evidence(&b));
}

// Java: EvidenceProbeTest#sparseLateEvidenceFallsBackToThePrefix
#[test]
fn sparse_late_evidence_falls_back_to_the_prefix() {
    for n in [1, 7, 8] {
        let mut b = ascii(40_000, 5);
        for i in 0..n {
            let s = format!("Norrgård {}", String::from_utf8(ascii(400, i)).unwrap());
            b.extend(w1252(&s));
        }
        let p = evidence(&b);
        if (n as usize) < evidence_probe::ACCEPT_HIGH {
            assert_eq!(prefix(&b), p, "{n}");
        } else {
            assert_eq!(n as usize, high_bytes(&p), "{n}");
        }
    }
}

// Java: EvidenceProbeTest#windowsStartOnDbcsCharacterBoundaries
#[test]
fn windows_start_on_dbcs_character_boundaries() {
    let sjis = Charset::for_name("windows-31j").unwrap();
    for split in 0..4 {
        let text = dbcs_text(split);
        // the prefix ends `split` bytes into the Japanese text
        let b = cat(&[
            &ascii(CT - split as usize, 6),
            &get_bytes(&text, "windows-31j"),
        ]);
        let pre = prefix(&b);
        let p = evidence(&b);
        assert!(p.len() > pre.len());
        let tail = sjis.decode(&p[pre.len()..]).unwrap();
        let whole = sjis.decode(&b).unwrap();
        for w in tail.split('\n').filter(|w| !w.is_empty()) {
            assert!(text.contains(w) || whole.contains(w), "misaligned: {w}");
        }
    }
}

// Java: EvidenceProbeTest#iso2022JpPastThePrefixIsWindowedToItsClosingEscape
#[test]
fn iso2022_jp_past_the_prefix_is_windowed_to_its_closing_escape() {
    let jp = get_bytes(
        &format!("Dear user, {} thanks.\n", JAPANESE.repeat(10)),
        "ISO-2022-JP",
    );
    let b = cat(&[&ascii(20_000, 7), &jp, &ascii(5_000, 8)]);
    assert_eq!(
        "windows-1252",
        detect(&cat(&[&ascii(20_000, 7), &ascii(5_000, 8)]))
    );
    let p = evidence(&b);
    let esc = index_of(&jp, &[0x1B, b'$', b'B']);
    let close = last_index_of(&jp, &[0x1B, b'(', b'B']);
    assert!(contains(&p, &jp[esc..close + 3]));
    assert_eq!("ISO-2022-JP", detect(&b));
}

// Java: EvidenceProbeTest#iso2022JpWithAStrayLateHighByteKeepsThePrefix
#[test]
fn iso2022_jp_with_a_stray_late_high_byte_keeps_the_prefix() {
    let jp = get_bytes(&JAPANESE.repeat(10), "ISO-2022-JP");
    let late = cat(&[&ascii(20_000, 9), &jp, &ascii(5_000, 10), &w1252("café")]);
    assert_eq!(prefix(&late), evidence(&late));
    // escapes inside the prefix: the prefix is evidence enough
    let early = cat(&[&jp, &ascii(20_000, 11), &w1252("café")]);
    assert_eq!(prefix(&early), evidence(&early));
    assert_eq!("ISO-2022-JP", detect(&early));
}

// Java: EvidenceProbeTest#hzRunIsWindowedWhole
#[test]
fn hz_run_is_windowed_whole() {
    let run = hz_run();
    let b = cat(&[&ascii(20_000, 12), &run, &ascii(5_000, 13)]);
    assert!(contains(&evidence(&b), &run));
    let stray = cat(&[&b, &w1252("café")]);
    assert_eq!(prefix(&stray), evidence(&stray));
}

// Java: EvidenceProbeTest#utf7RunIsWindowed
#[test]
fn utf7_run_is_windowed() {
    let run = b"+BB8EQAQ4BDIENQRC-";
    let b = cat(&[&ascii(20_000, 14), run, &ascii(5_000, 15)]);
    assert!(contains(&evidence(&b), run));
    let stray = cat(&[&b, &w1252("café")]);
    assert_eq!(prefix(&stray), evidence(&stray));
}

// Java: EvidenceProbeTest#evidenceIsFoundAtEveryAlignment
#[test]
fn evidence_is_found_at_every_alignment() {
    let hz = b"~{<:WS~}";
    let fake = b"a+b c~d ~~ +0100 ";
    let latin = w1252("éèêëàâçô");
    for shift in 0..10 {
        let b = cat(&[
            &ascii(30_000 + shift, 19),
            fake,
            &ascii(3_000, 20),
            hz,
            &ascii(3_000, 21),
        ]);
        assert!(contains(&evidence(&b), hz), "hz at shift {shift}");
        let h = cat(&[
            &ascii(30_000 + shift, 22),
            fake,
            &ascii(3_000, 23),
            &latin,
            &ascii(3_000, 24),
        ]);
        assert!(
            contains(&evidence(&h), &latin),
            "high bytes at shift {shift}"
        );
    }
}

// Java: EvidenceProbeTest#signatureWindowsAreBounded
#[test]
fn signature_windows_are_bounded() {
    let mut b = ascii(20_000, 18);
    for i in 0..3_000 {
        b.extend(format!("~{{{}~}}", "ab".repeat(15)).bytes());
        b.extend(ascii(100, i));
    }
    let extra = evidence(&b).len() - prefix(&b).len();
    assert!(
        extra > evidence_probe::SIG_BUDGET && extra < evidence_probe::SIG_BUDGET + 1_000,
        "evidence bytes {extra}"
    );
}

// Java: EvidenceProbeTest#ibm424WithLateLatinKeepsThePrefix
#[test]
fn ibm424_with_late_latin_keeps_the_prefix() {
    // IBM424's Hebrew letters are all below 0x80; digits and Latin
    // letters later on are not
    let b = cat(&[
        &get_bytes(&HEBREW.repeat(300), "IBM424"),
        &get_bytes(&LATIN.repeat(3), "IBM424"),
    ]);
    let pre = prefix(&b);
    assert_eq!(0, high_bytes(&pre));
    let p = evidence(&b);
    assert!(p.len() > pre.len());
    assert_eq!(pre, p[..pre.len()]);
    assert_eq!("IBM424", detect(&b));
}

// Java: EvidenceProbeTest#ibm420PrefixIsKeptWhole
#[test]
fn ibm420_prefix_is_kept_whole() {
    let b = cat(&[
        &get_bytes(&ARABIC.repeat(300), "IBM420"),
        &get_bytes(&LATIN.repeat(3), "IBM420"),
    ]);
    let pre = prefix(&b);
    let p = evidence(&b);
    assert_eq!(pre, p[..pre.len()]);
    assert_eq!("IBM420", detect(&b));
}

// Java: EvidenceProbeTest#streamsUseTheSmallerCap
#[test]
fn streams_use_the_smaller_cap() {
    let late_utf8 = utf8(&RUSSIAN.repeat(20));
    let b = cat(&[&ascii(1_200_000, 16), &late_utf8]);
    let mut tis = TikaInputStream::get(ByteArrayInputStream::new(b.clone()));
    assert_eq!(prefix(&b), evidence_probe::read(&mut tis, CT, RC).unwrap());
    assert_eq!(0, tis.get_position());

    let dir = std::env::temp_dir().join(format!("tika-rs-evidence-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("late.txt");
    std::fs::write(&f, &b).unwrap();
    {
        let mut tis = TikaInputStream::from_path(&f).unwrap();
        assert!(contains(
            &evidence_probe::read(&mut tis, CT, RC).unwrap(),
            &late_utf8[..64]
        ));
        assert_eq!(0, tis.get_position());
        let mut all = Vec::new();
        std::io::Read::read_to_end(&mut tis, &mut all).unwrap();
        assert_eq!(b, all);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

// Java: EvidenceProbeTest#probeIsCachedUnderItsKind
#[test]
fn probe_is_cached_under_its_kind() {
    let b = cat(&[&ascii(40_000, 17), &utf8(&RUSSIAN.repeat(20))]);
    let ctx: Arc<SharedEncodingDetectorContext> =
        Arc::new(Mutex::new(EncodingDetectorContext::new()));
    let mut pc = ParseContext::new();
    pc.set_arc(Some(Arc::clone(&ctx)));
    let mut tis = TikaInputStream::from_bytes(b.clone());
    let top = DET
        .detect(Some(&mut tis), &mut Metadata::new(), &mut pc)
        .unwrap()
        .remove(0);
    assert_eq!("UTF-8", top.get_charset().name());
    let ctx = ctx.lock().unwrap();
    let cache = ctx.get_probe_cache();
    let ct = i32::try_from(CT).unwrap();
    let rc = i32::try_from(RC).unwrap();
    assert_eq!(
        evidence(&b),
        *cache.get_kind(evidence_probe::KIND, ct, rc).unwrap()
    );
    assert_eq!(None, cache.get(ct, rc));
}
