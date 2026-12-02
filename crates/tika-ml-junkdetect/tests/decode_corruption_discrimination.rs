// SPDX-License-Identifier: Apache-2.0

//! Port of `DecodeCorruptionDiscriminationTest`: languageness is monotonic
//! under decode corruption.

use tika_core::java::lang::is_letter;
use tika_core::quality::TextQualityDetector;
use tika_ml_junkdetect::JunkDetector;

fn languageness(s: &str) -> f32 {
    JunkDetector::load_from_classpath()
        .unwrap()
        .score(s)
        .get_z_score()
}

const CLEAN: &str = "Die n\u{E4}chste Stunde beginnt am Montag um neun Uhr im gro\u{DF}en Saal f\u{FC}r alle Anf\u{E4}nger";

// Java: DecodeCorruptionDiscriminationTest#cleanOutscoresFffdBrokenWord
#[test]
fn clean_outscores_fffd_broken_word() {
    let fffd = "Die n\u{FFFD}chste Stunde beginnt am Montag um neun Uhr im gro\u{FFFD}en Saal f\u{FFFD}r alle Anf\u{FFFD}nger";
    let (clean, broken) = (languageness(CLEAN), languageness(fffd));
    assert!(clean > broken, "clean={clean} fffd={broken}");
}

// Java: DecodeCorruptionDiscriminationTest#cleanOutscoresWrongAccentedLetter
#[test]
fn clean_outscores_wrong_accented_letter() {
    let wrong = "Die n\u{E5}chste Stunde beginnt am Montag um neun Uhr im gro\u{FE}en Saal f\u{FF}r alle Anf\u{E5}nger";
    let (clean, broken) = (languageness(CLEAN), languageness(wrong));
    assert!(clean > broken, "clean={clean} wrong={broken}");
}

/// `Character.toUpperCase(char)` on the test's ASCII text.
fn to_title_case(s: &str) -> String {
    let mut start = true;
    s.chars()
        .map(|c| {
            if c.is_ascii_whitespace() {
                start = true;
                c
            } else if start {
                start = false;
                c.to_ascii_uppercase()
            } else {
                c
            }
        })
        .collect()
}

fn to_alternating_case(s: &str) -> String {
    let mut up = false;
    s.chars()
        .map(|c| {
            if is_letter(u32::from(c)) {
                let out = if up {
                    c.to_ascii_uppercase()
                } else {
                    c.to_ascii_lowercase()
                };
                up = !up;
                out
            } else {
                c
            }
        })
        .collect()
}

// Java: DecodeCorruptionDiscriminationTest#allCapsAndTitleOutscoreAlternatingCase
#[test]
fn all_caps_and_title_outscore_alternating_case() {
    let lower = "international organization standards committee meeting";
    let l_lower = languageness(lower);
    let l_all = languageness(&lower.to_uppercase());
    let l_title = languageness(&to_title_case(lower));
    let l_alt = languageness(&to_alternating_case(lower));
    assert!(l_all > l_alt, "allCaps={l_all} alt={l_alt}");
    assert!(l_title > l_alt, "title={l_title} alt={l_alt}");
    assert!(l_all > l_lower - 1.0, "allCaps={l_all} lower={l_lower}");
}

// Java: DecodeCorruptionDiscriminationTest#allCapsCyrillicOutscoresGibberishDecode
#[test]
fn all_caps_cyrillic_outscores_gibberish_decode() {
    let all_caps = "МУЗЕЙ БУДУЩЕГО";
    let lower = "музей будущего";
    let gibberish = "лсгеи асдсыецн";
    let (l_all, l_lower, l_junk) = (
        languageness(all_caps),
        languageness(lower),
        languageness(gibberish),
    );
    assert!(l_all > l_junk, "allCaps={l_all} gibberish={l_junk}");
    assert!(
        l_all > 0.0 && l_all > l_junk + 1.0,
        "allCaps={l_all} lower={l_lower} gibberish={l_junk}"
    );
}
