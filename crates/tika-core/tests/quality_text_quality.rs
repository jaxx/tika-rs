// SPDX-License-Identifier: Apache-2.0

//! `TextQualityScore`, `TextQualityComparison` and the detector trait (no
//! Java test class); the `toString` expectations are JDK 21's.

use tika_core::quality::{TextQualityComparison, TextQualityDetector, TextQualityScore};

fn a() -> TextQualityScore {
    TextQualityScore::with_coverage(-2.0625, 0.0625, -3.5, -0.5, Some("LATIN"), 0.875)
}

fn b() -> TextQualityScore {
    TextQualityScore::new(1.2345, 0.9, 0.0, 2.5, Some("CYRILLIC"))
}

#[test]
fn scores_print_as_java() {
    assert_eq!(
        "TextQualityScore[z=-2.063 p=0.063 ci=(-3.500,-0.500) script=LATIN coverage=0.875]",
        a().to_string()
    );
    assert_eq!(
        "TextQualityScore[z=1.235 p=0.900 ci=(0.000,2.500) script=CYRILLIC coverage=NaN]",
        b().to_string()
    );
    let unknown = TextQualityScore::new(TextQualityScore::UNKNOWN, 0.0, 0.0, 0.0, None);
    assert!(unknown.is_unknown());
    assert_eq!("TextQualityScore[UNKNOWN script=null]", unknown.to_string());
    let unmodeled =
        TextQualityScore::with_coverage(-0.0, 1.0, f32::NEG_INFINITY, f32::INFINITY, None, 0.0);
    assert!(unmodeled.is_unmodeled());
    assert_eq!(
        "TextQualityScore[z=-0.000 p=1.000 ci=(-Infinity,Infinity) script=null coverage=0.000]",
        unmodeled.to_string()
    );
    assert!(!b().is_unmodeled(), "NaN coverage is not 0");
    assert_eq!(Some("LATIN"), a().get_dominant_script());
    assert_eq!((-3.5, -0.5), (a().get_ci_low(), a().get_ci_high()));
}

#[test]
fn comparisons_print_as_java() {
    let c = TextQualityComparison::new("cp1251", 3.2965, a(), b(), "cp1252", "cp1251");
    assert_eq!(
        "TextQualityComparison[winner=cp1251 delta=3.296 \
         A=cp1252(TextQualityScore[z=-2.063 p=0.063 ci=(-3.500,-0.500) script=LATIN coverage=0.875]) \
         B=cp1251(TextQualityScore[z=1.235 p=0.900 ci=(0.000,2.500) script=CYRILLIC coverage=NaN])]",
        c.to_string()
    );
    assert_eq!(("cp1252", "cp1251"), (c.label_a(), c.label_b()));
    assert_eq!(b().to_string(), c.score_b().to_string());
}

/// Scores by the share of ASCII letters.
struct Letters;

impl TextQualityDetector for Letters {
    fn score(&self, text: &str) -> TextQualityScore {
        if text.is_empty() {
            return TextQualityScore::new(TextQualityScore::UNKNOWN, 0.0, 0.0, 0.0, None);
        }
        let letters = text.chars().filter(char::is_ascii_alphabetic).count() as f32;
        let share = letters / text.chars().count() as f32;
        TextQualityScore::with_coverage(share * 4.0 - 4.0, share, 0.0, 0.0, Some("LATIN"), 1.0)
    }

    fn compare(&self, label_a: &str, a: &str, label_b: &str, b: &str) -> TextQualityComparison {
        let (sa, sb) = (self.score(a), self.score(b));
        let winner = if sa.get_z_score() >= sb.get_z_score() {
            label_a
        } else {
            label_b
        };
        let delta = (sa.get_z_score() - sb.get_z_score()).abs();
        TextQualityComparison::new(winner, delta, sa, sb, label_a, label_b)
    }
}

#[test]
fn a_detector_arbitrates() {
    let detector: &dyn TextQualityDetector = &Letters;
    assert!(detector.score("").is_unknown());
    let c = detector.compare("cp1252", "Ã©tÃ©", "utf-8", "ete");
    assert_eq!("utf-8", c.winner());
    assert!(c.delta() > 1.0);
}
