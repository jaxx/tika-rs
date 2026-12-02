// SPDX-License-Identifier: Apache-2.0

//! Port of `JunkFilterEncodingDetectorTest`: the rules that decide without
//! the model, the hashed arbitration with the bundled model, and pinned
//! behaviour on synthesized bytes.

mod common;

use common::{bundled, context_with, cs, er, get_bytes};
use tika_core::detect::{EncodingDetector, EncodingResult, ResultType};
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::parser::ParseContext;
use tika_ml_junkdetect::hashed_arbitration::decide_candidates;
use tika_ml_junkdetect::{JunkFilterEncodingDetector, expand_html_entities, windows_sibling};

use ResultType::{Declarative, Statistical, Structural};

fn filter() -> JunkFilterEncodingDetector {
    JunkFilterEncodingDetector::with_model(Some(bundled()))
}

fn detect(
    detector: &JunkFilterEncodingDetector,
    bytes: &[u8],
    pc: &mut ParseContext,
) -> Vec<EncodingResult> {
    let mut tis = TikaInputStream::from_bytes(bytes.to_vec());
    detector
        .detect(Some(&mut tis), &mut Metadata::new(), pc)
        .unwrap()
}

// Java: JunkFilterEncodingDetectorTest#picksPreferredCharsetFromTwoCandidates
#[test]
fn picks_preferred_charset_from_two_candidates() {
    // non-ASCII bytes so the decodes differ
    let bytes = "café résumé naïve".as_bytes();
    let (_, mut pc) = context_with(vec![
        er("UTF-8", 0.5, Statistical),
        er("windows-1252", 0.5, Statistical),
    ]);
    let out = detect(&filter(), bytes, &mut pc);
    assert_eq!(1, out.len(), "Expected exactly one result");
    assert_eq!(cs("UTF-8"), out[0].get_charset());
}

// Java: JunkFilterEncodingDetectorTest#noopWithoutAModel
#[test]
fn noop_without_a_model() {
    let (_, mut pc) = context_with(vec![
        er("UTF-8", 0.5, Statistical),
        er("windows-1252", 0.5, Statistical),
    ]);
    let out = detect(
        &JunkFilterEncodingDetector::with_model(None),
        b"hello",
        &mut pc,
    );
    assert!(out.is_empty(), "no model -> the filter is a no-op");
}

// Java: JunkFilterEncodingDetectorTest#noopWhenOnlyOneCandidate
#[test]
fn noop_when_only_one_candidate() {
    let (_, mut pc) = context_with(vec![er("UTF-8", 0.9, Declarative)]);
    assert!(detect(&filter(), b"hello", &mut pc).is_empty());
}

// Java: JunkFilterEncodingDetectorTest#noopWhenAllDecodingsIdentical
#[test]
fn noop_when_all_decodings_identical() {
    let (ctx, mut pc) = context_with(vec![
        er("UTF-8", 0.5, Statistical),
        er("windows-1252", 0.5, Statistical),
    ]);
    assert!(detect(&filter(), b"plain ascii content", &mut pc).is_empty());
    assert_eq!(
        Some("junk-filter-identical-decodings"),
        ctx.lock().unwrap().get_arbitration_info()
    );
}

/// `<a x="..">plain body</a>` with `hi` as the attribute's high bytes: all
/// non-ASCII lives in markup, so every candidate's stripped text ties.
fn markup_with_high_bytes(hi: &[u8]) -> Vec<u8> {
    [
        b"<a x=\"".as_slice(),
        hi,
        b"\">plain ascii body text here</a>".as_slice(),
    ]
    .concat()
}

fn assert_rule(declared: &str, hi: &[u8], expected: &str, info: &str) {
    let (ctx, mut pc) = context_with(vec![
        er(declared, 0.9, Declarative),
        er("UTF-8", 0.95, Structural),
    ]);
    let out = detect(&filter(), &markup_with_high_bytes(hi), &mut pc);
    assert_eq!(1, out.len());
    assert_eq!(cs(expected), out[0].get_charset());
    assert_eq!(Some(info), ctx.lock().unwrap().get_arbitration_info());
}

// Java: JunkFilterEncodingDetectorTest#structuralUtf8OverridesDeclaredLatin
#[test]
fn structural_utf8_overrides_declared_latin() {
    // declared x-MacRoman, but é = C3 A9 is UTF-8 in markup only
    assert_rule(
        "x-MacRoman",
        &[0xC3, 0xA9],
        "UTF-8",
        "junk-filter-prefer-structural",
    );
}

// Java: JunkFilterEncodingDetectorTest#structuralUtf8DefersToDeclaredCjkWithoutWideSequence
#[test]
fn structural_utf8_defers_to_declared_cjk_without_wide_sequence() {
    // a 2-byte sequence a legacy CJK pair can fake: keep the declaration
    assert_rule(
        "Shift_JIS",
        &[0xC3, 0xA9],
        "Shift_JIS",
        "junk-filter-prefer-declarative",
    );
}

// Java: JunkFilterEncodingDetectorTest#structuralUtf8OverridesDeclaredCjkWithWideSequence
#[test]
fn structural_utf8_overrides_declared_cjk_with_wide_sequence() {
    // 日 = E6 97 A5: unfakeable by a 2-byte CJK pair
    assert_rule(
        "Shift_JIS",
        &[0xE6, 0x97, 0xA5],
        "UTF-8",
        "junk-filter-prefer-structural",
    );
}

// Java: JunkFilterEncodingDetectorTest#koreanTextNotMisarbitragedToChinese
/// The bundled model, loaded by the default constructor.
#[test]
fn korean_text_not_misarbitraged_to_chinese() {
    let bytes = get_bytes(
        "초록샘 새벽교회 주일말씀 열린침례교회 한국교회",
        "x-windows-949",
    );
    // GB18030 first, so the model must beat the insertion-order tiebreak
    let (_, mut pc) = context_with(vec![
        er("GB18030", 1.0, Statistical),
        er("x-windows-949", 1.0, Statistical),
    ]);
    let out = detect(&JunkFilterEncodingDetector::new(), &bytes, &mut pc);
    assert_eq!(1, out.len(), "Expected exactly one result");
    assert_eq!(
        cs("x-windows-949"),
        out[0].get_charset(),
        "Korean text must arbitrate to x-windows-949, not GB18030"
    );
}

// Java: JunkFilterEncodingDetectorTest#expandHtmlEntities_numericDecimalResolvesToCodepoint
#[test]
fn expand_html_entities_numeric_decimal_resolves_to_codepoint() {
    assert_eq!("\u{0D4D}", expand_html_entities("&#3405;"));
    assert_eq!("a\u{0D4D}b", expand_html_entities("a&#3405;b"));
}

// Java: JunkFilterEncodingDetectorTest#expandHtmlEntities_numericHexResolvesToCodepoint
#[test]
fn expand_html_entities_numeric_hex_resolves_to_codepoint() {
    assert_eq!("中", expand_html_entities("&#x4E2D;"));
    assert_eq!("中", expand_html_entities("&#x4e2d;"));
}

// Java: JunkFilterEncodingDetectorTest#expandHtmlEntities_namedReferences
#[test]
fn expand_html_entities_named_references() {
    assert_eq!("&", expand_html_entities("&amp;"));
    assert_eq!("<", expand_html_entities("&lt;"));
    assert_eq!(">", expand_html_entities("&gt;"));
    assert_eq!("\"", expand_html_entities("&quot;"));
    assert_eq!("a & b < c", expand_html_entities("a &amp; b &lt; c"));
}

// Java: JunkFilterEncodingDetectorTest#expandHtmlEntities_malformedPassesThrough
#[test]
fn expand_html_entities_malformed_passes_through() {
    assert_eq!("&#3405", expand_html_entities("&#3405"));
    assert_eq!("&unknown;", expand_html_entities("&unknown;"));
}

// Java: JunkFilterEncodingDetectorTest#expandHtmlEntities_mixedEntityAndRawCodepoints
#[test]
fn expand_html_entities_mixed_entity_and_raw_codepoints() {
    assert_eq!("ത്ര", expand_html_entities("ത&#3405;ര"));
}

// Java: JunkFilterEncodingDetectorTest#filterAppliesTheHashedArbitration
/// The filter returns HashedArbitration's pick for the candidates it
/// reports.
#[test]
fn filter_applies_the_hashed_arbitration() {
    let model = bundled();
    let detector = filter();
    for (text, source) in [
        (
            "Der Preis betr\u{e4}gt 5 \u{20ac} pro St\u{fc}ck und Woche",
            "ISO-8859-15",
        ),
        (
            "Le minist\u{e8}re a \u{e9}t\u{e9} cr\u{e9}\u{e9} \u{e0} Paris o\u{f9} il r\u{e9}side",
            "UTF-8",
        ),
    ] {
        let bytes = get_bytes(text, source);
        let (ctx, mut pc) = context_with(vec![
            er("windows-1252", 0.9, Statistical),
            er(source, 0.9, Declarative),
        ]);
        let d = {
            let mut tis = TikaInputStream::from_bytes(bytes.clone());
            let c = detector
                .candidates(Some(&mut tis), &mut ctx.lock().unwrap())
                .unwrap()
                .unwrap();
            decide_candidates(&model, &c)
        };
        assert_eq!(
            d.pick(),
            detect(&detector, &bytes, &mut pc)[0].get_charset()
        );
        let expected = if d.pick() == d.get_champion() {
            "junk-filter-hashed"
        } else {
            "junk-filter-hashed-deferred"
        };
        assert_eq!(Some(expected), ctx.lock().unwrap().get_arbitration_info());
        assert_eq!(cs(source), d.pick(), "{text}");
    }
}

// Java: JunkFilterEncodingDetectorTest#structuralUtf8BeatsDeclaredAndStatisticalLatin
#[test]
fn structural_utf8_beats_declared_and_statistical_latin() {
    let bytes = "Le minist\u{e8}re a \u{e9}t\u{e9} cr\u{e9}\u{e9} \u{e0} Paris o\u{f9} il r\u{e9}side depuis la r\u{e9}forme."
        .as_bytes();
    let (_, mut pc) = context_with(vec![
        er("windows-1252", 1.0, Declarative),
        er("UTF-8", 1.0, Structural),
        er("windows-1252", 0.6, Statistical),
    ]);
    assert_eq!(
        cs("UTF-8"),
        detect(&filter(), bytes, &mut pc)[0].get_charset()
    );
}

/// Polish whose letters read the same in ISO-8859-2 and windows-1250; only
/// the ellipsis differs.
fn polish_with_ellipsis() -> Vec<u8> {
    get_bytes(
        "<p>Z\u{142}oty \u{17c}\u{f3}\u{142}w pe\u{142}z\u{142} bardzo wolno\u{2026} a\u{17c} do rzeki.</p>",
        "windows-1250",
    )
}

// Java: JunkFilterEncodingDetectorTest#c1PunctuationUpgradesIsoToWindowsSibling
#[test]
fn c1_punctuation_upgrades_iso_to_windows_sibling() {
    assert_eq!(
        Some(cs("windows-1250")),
        windows_sibling(cs("ISO-8859-2"), &polish_with_ellipsis())
    );
    assert_eq!(
        Some(cs("windows-1252")),
        windows_sibling(
            cs("ISO-8859-15"),
            &get_bytes("Il a dit \u{201c}oui\u{201d}.", "windows-1252")
        )
    );
}

// Java: JunkFilterEncodingDetectorTest#c1ByteDoesNotOverrideDifferingLetters
/// A letter that differs between the siblings means the text decides.
#[test]
fn c1_byte_does_not_override_differing_letters() {
    let mut bytes = get_bytes(
        "Zielona \u{142}\u{105}ka \u{15b}wieci\u{2026}",
        "ISO-8859-2",
    );
    *bytes.last_mut().unwrap() = 0x85;
    assert_eq!(None, windows_sibling(cs("ISO-8859-2"), &bytes));
}

// Java: JunkFilterEncodingDetectorTest#utf8ContinuationByteIsNotC1Evidence
/// UTF-8 ß (C3 9F) read as Latin is mojibake; its 0x9F is not evidence.
#[test]
fn utf8_continuation_byte_is_not_c1_evidence() {
    assert_eq!(
        None,
        windows_sibling(cs("ISO-8859-15"), "Schlie\u{df}en".as_bytes())
    );
}

// Java: JunkFilterEncodingDetectorTest#c1ByteUndefinedInSiblingIsNotEvidence
/// 0x8D is undefined in windows-1253.
#[test]
fn c1_byte_undefined_in_sibling_is_not_evidence() {
    assert_eq!(
        None,
        windows_sibling(cs("ISO-8859-7"), &[b'a', b' ', 0x8D, b' ', b'b'])
    );
}

// Java: JunkFilterEncodingDetectorTest#onlyIsoPicksHaveASibling
#[test]
fn only_iso_picks_have_a_sibling() {
    assert_eq!(
        None,
        windows_sibling(cs("windows-1250"), &polish_with_ellipsis())
    );
    assert_eq!(None, windows_sibling(cs("ISO-8859-2"), b"plain ascii"));
}

// Java: JunkFilterEncodingDetectorTest#declaredIsoWithWindowsEllipsisDetectsAsWindows
#[test]
fn declared_iso_with_windows_ellipsis_detects_as_windows() {
    let (_, mut pc) = context_with(vec![
        er("ISO-8859-2", 1.0, Declarative),
        er("ISO-8859-2", 0.9, Statistical),
        er("windows-1250", 0.8, Statistical),
    ]);
    assert_eq!(
        cs("windows-1250"),
        detect(&filter(), &polish_with_ellipsis(), &mut pc)[0].get_charset()
    );
}
