// SPDX-License-Identifier: Apache-2.0

//! Port of `UnmodeledScriptTest`: real text in a script the bundled model
//! has no table for reads as unmodeled (coverage 0, not junk), and modeled
//! scripts are unaffected.

mod common;

use common::JavaRandom;
use tika_core::java::lang::UnicodeScript;
use tika_core::quality::TextQualityDetector;
use tika_ml_junkdetect::{JunkDetector, MIN_COVERAGE};

fn detector() -> JunkDetector {
    JunkDetector::load_from_classpath().unwrap()
}

fn trained(d: &JunkDetector, script: &str) -> bool {
    d.get_model()
        .get_trained_scripts()
        .contains(&UnicodeScript::value_of(script).unwrap())
}

// Java: UnmodeledScriptTest#unmodeledScriptIsNotJunk
#[test]
fn unmodeled_script_is_not_junk() {
    let d = detector();
    for (script, text) in [
        (
            "YI",
            "ꆈꌠꁱꂷ ꀉꂾꑭꇬ ꌋꆀꃅꑍ ꆈꌠꉙ ꀊꁨꌠ ꄉꈌꌠ ꑳꌠꆏ ꃅꐥꇬ ꌠꅇ",
        ),
        (
            "MONGOLIAN",
            "ᠮᠣᠩᠭᠣᠯ ᠤᠯᠤᠰ ᠪᠣᠯ ᠳᠣᠷᠤᠨᠠᠳᠤ ᠠᠽᠢ ᠶᠢᠨ ᠬᠣᠢᠳᠤ ᠬᠡᠰᠡᠭ ᠲᠦ ᠣᠷᠣᠰᠢᠳᠠᠭ",
        ),
        (
            "CANADIAN_ABORIGINAL",
            "ᐃᓄᒃᑎᑐᑦ ᐅᖃᐅᓯᖅ ᐃᓄᐃᑦ ᐅᖃᐅᓯᖓᑦ ᑲᓇᑕᒥ ᓄᓇᕗᒻᒥ ᐊᒻᒪ ᓄᓇᕕᒻᒥ",
        ),
        ("CHEROKEE", "ᏣᎳᎩ ᎦᏬᏂᎯᏍᏗ ᎠᏂᏴᏫᏯ ᎤᏂᎦᏚ ᏚᏂᏃᎮᎴ ᏣᎳᎩ ᎠᏰᎵ ᏓᎵᏍᏓᏴᏗ"),
        ("ADLAM", "𞤀𞤣𞤤𞤢𞤥 𞤫𞤼𞤵 𞤦𞤭𞤲𞤣𞤭 𞤯𞤫𞤲𞤺𞤢𞤤 𞤆𞤵𞤤𞤢𞤪 𞤲𞤣𞤫𞤪 𞤀𞤬𞤪𞤭𞤳𞤢"),
    ] {
        assert!(!trained(&d, script), "{script} should be unmodeled");
        let s = d.score(text);
        assert!(s.is_unmodeled(), "coverage should be 0: {s}");
        assert_eq!(Some(script), s.get_dominant_script());
        assert!(s.is_unknown(), "unmodeled-script text must be unknown: {s}");
    }
}

// Java: UnmodeledScriptTest#modeledScriptFullyCovered
#[test]
fn modeled_script_fully_covered() {
    let d = detector();
    for (script, text) in [
        (
            "GREEK",
            "Η Ελλάδα είναι χώρα της νοτιοανατολικής Ευρώπης. Άρθρα για την ιστορία της χώρας.",
        ),
        (
            "LATIN",
            "The quick brown fox jumps over the lazy dog and keeps running down the road.",
        ),
        (
            "CYRILLIC",
            "Москва является столицей России и крупнейшим городом страны.",
        ),
        (
            "HIRAGANA",
            "これはひらがなのぶんしょうです。きょうはいいてんきですね。",
        ),
        (
            "KATAKANA",
            "コンピュータのソフトウェアをインストールしてください。",
        ),
    ] {
        assert!(trained(&d, script), "{script}");
        let s = d.score(text);
        assert!((1.0 - s.get_coverage()).abs() <= 1e-6, "{s}");
        assert_eq!(Some(script), s.get_dominant_script());
        assert!(s.get_z_score() > 0.0, "{s}");
    }
}

// Java: UnmodeledScriptTest#mixedTextIsPartiallyCovered
#[test]
fn mixed_text_is_partially_covered() {
    let s = detector().score("Mongolia ᠮᠣᠩᠭᠣᠯ ᠤᠯᠤᠰ ᠪᠣᠯ ᠳᠣᠷᠤᠨᠠᠳᠤ is a country in East Asia.");
    assert_eq!(Some("LATIN"), s.get_dominant_script());
    assert!(s.get_coverage() > 0.0 && s.get_coverage() < 1.0, "{s}");
}

// Java: UnmodeledScriptTest#mostlyUnmodeledTextIsUnknown
/// Clean text mostly in an untrained script scores like junk, so below
/// MIN_COVERAGE it is unknown.
#[test]
fn mostly_unmodeled_text_is_unknown() {
    let d = detector();
    let s = d.score("Mongolia ᠮᠣᠩᠭᠣᠯ ᠤᠯᠤᠰ ᠪᠣᠯ ᠳᠣᠷᠤᠨᠠᠳᠤ ᠠᠽᠢ ᠶᠢᠨ ᠬᠣᠢᠳᠤ is a country.");
    assert!(
        s.get_coverage() > 0.0 && s.get_coverage() < MIN_COVERAGE,
        "{s}"
    );
    assert!(s.is_unknown() && !s.is_unmodeled(), "{s}");
    let mostly_latin = d.score(
        "The Mongolian name of the country, ᠮᠣᠩᠭᠣᠯ, is written in the traditional script, which runs in vertical columns from left to right across the page.",
    );
    assert!(
        mostly_latin.get_coverage() >= MIN_COVERAGE && !mostly_latin.is_unknown(),
        "{mostly_latin}"
    );
}

// Java: UnmodeledScriptTest#unmodeledScriptSaladIsJunk
#[test]
fn unmodeled_script_salad_is_junk() {
    let pool: Vec<char> = "ꆈꌠꁱꂷᠮᠣᠩᠭᐃᓄᒃᑎᏣᎳᎩᎦ".chars().collect();
    let mut r = JavaRandom::new(20261103);
    let mut sb = String::new();
    for _ in 0..60 {
        sb.push(pool[r.next_usize(pool.len())]);
        if r.next_int(5) == 0 {
            sb.push(' ');
        }
    }
    let s = detector().score(&sb);
    assert!(
        s.is_unmodeled() && s.is_unknown(),
        "no trained letters: nothing to judge: {s}"
    );
}

// Java: UnmodeledScriptTest#letterFreeTextDoesNotOutscoreProse
#[test]
fn letter_free_text_does_not_outscore_prose() {
    let d = detector();
    let prose = d
        .score("Москва является столицей России и крупнейшим городом.")
        .get_z_score();
    for letter_free in [
        "      \n\n\t   ",
        "╔══╗ ║░░║ ╚══╝ ▒▓█ ┌─┐",
        "2026-11-03 3.14159",
    ] {
        let s = d.score(letter_free);
        assert!(s.get_coverage().is_nan(), "{s}");
        assert!(
            s.is_unknown() && prose > 0.0,
            "letter-free text must be unknown: {s}"
        );
    }
}
