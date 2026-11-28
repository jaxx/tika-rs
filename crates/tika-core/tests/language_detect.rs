// SPDX-License-Identifier: Apache-2.0

//! `LanguageNamesTest`, plus `LanguageResult`, the `LanguageDetector`
//! defaults, `LanguageWriter` and `LanguageHandler` over a test detector.

mod common;

use std::collections::{BTreeSet, HashMap};
use std::io;

use common::panic_msg;
use tika_core::java::io::Writer;
use tika_core::language::detect::{
    BUFFER_LENGTH, LanguageConfidence, LanguageDetector, LanguageDetectorSettings, LanguageHandler,
    LanguageResult, LanguageWriter, get_default_language_detector, get_language_detectors,
    language_names,
};
use tika_core::sax::ContentHandler;

// Java: LanguageNamesTest#test
#[test]
fn test() {
    // macro language + language == language
    let language_a = language_names::normalize_name("zh-yue");
    let language_b = language_names::normalize_name("yue");
    assert!(language_names::equals(&language_a, &language_b));
}

#[test]
fn language_names() {
    assert_eq!(
        "en-US",
        language_names::make_name(Some("EN"), None, Some("us"))
    );
    assert_eq!(
        "zh-Hant-TW",
        language_names::make_name(Some("zh"), Some("hant"), Some("TW"))
    );
    assert_eq!("und", language_names::make_name(None, None, None));
    assert_eq!(
        "Ill-formed region: USA [at index 0]",
        panic_msg(|| language_names::make_name(Some("en"), None, Some("USA")))
    );
    assert_eq!("he", language_names::normalize_name("iw"));
    assert!(!language_names::equals("en", "en-Latn"));
    assert!(!language_names::is_macro_language("zh"));
    assert!(!language_names::has_macro_language("yue"));
    assert_eq!("nb", language_names::get_macro_language("nb"));
}

#[test]
fn language_result() {
    let zh_cn = LanguageResult::new("zh-CN", LanguageConfidence::High, 0.9);
    // the javadoc's table
    assert!(!LanguageResult::new("en", LanguageConfidence::High, 1.0).is_language("zh"));
    assert!(LanguageResult::new("zh", LanguageConfidence::High, 1.0).is_language("zh"));
    assert!(zh_cn.is_language("zh"));
    assert!(LanguageResult::new("zh", LanguageConfidence::High, 1.0).is_language("zh-CN"));
    assert!(!LanguageResult::new("zh-TW", LanguageConfidence::High, 1.0).is_language("zh-CN"));
    assert!(LanguageResult::new("zh-cn", LanguageConfidence::High, 1.0).is_language("zh-CN"));
    // trailing empty parts are dropped, as Java's split
    assert!(zh_cn.is_language("zh-"));

    assert!(zh_cn.is_reasonably_certain());
    assert!(!zh_cn.is_unknown());
    assert_eq!(zh_cn.get_raw_score(), zh_cn.get_confidence_score());
    assert_eq!("zh-CN: HIGH (0.900000)", zh_cn.to_string());
    let null = LanguageResult::null();
    assert!(null.is_unknown());
    assert_eq!(": NONE (0.000000)", null.to_string());
    let scored = LanguageResult::with_confidence_score("fr", LanguageConfidence::Low, 0.25, 0.5);
    assert_eq!(0.5, scored.get_confidence_score());
    assert_eq!("fr: LOW (0.250000)", scored.to_string());
}

/// Records the runs it is given; "enough" after `enough_after` runs.
#[derive(Default)]
struct Recording {
    settings: LanguageDetectorSettings,
    runs: Vec<String>,
    resets: usize,
    enough_after: Option<usize>,
}

impl LanguageDetector for Recording {
    fn settings(&self) -> &LanguageDetectorSettings {
        &self.settings
    }

    fn settings_mut(&mut self) -> &mut LanguageDetectorSettings {
        &mut self.settings
    }

    fn load_models(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn load_models_for(&mut self, _languages: &BTreeSet<String>) -> io::Result<()> {
        Ok(())
    }

    fn has_model(&self, language: &str) -> bool {
        language == "en"
    }

    fn set_priors(&mut self, _p: &HashMap<String, f32>) -> io::Result<()> {
        Ok(())
    }

    fn reset(&mut self) {
        self.runs.clear();
        self.resets += 1;
    }

    fn add_text_run(&mut self, text: &str) {
        self.runs.push(text.to_string());
    }

    fn has_enough_text(&self) -> bool {
        self.enough_after.is_some_and(|n| self.runs.len() >= n)
    }

    fn detect_all(&self) -> Vec<LanguageResult> {
        let text = self.runs.concat();
        if text.contains("the") {
            vec![LanguageResult::new("en", LanguageConfidence::High, 1.0)]
        } else {
            vec![LanguageResult::null()]
        }
    }
}

#[test]
fn add_text_runs() {
    let mut d = Recording::default();
    d.add_text("short");
    assert_eq!(vec!["short"], d.runs);

    // long text: runs of BUFFER_LENGTH until there is enough
    let mut d = Recording {
        enough_after: Some(2),
        ..Default::default()
    };
    d.add_text(&"a".repeat(BUFFER_LENGTH * 3 + 5));
    assert_eq!(2, d.runs.len());
    assert!(d.runs.iter().all(|r| r.len() == BUFFER_LENGTH));

    let mut d = Recording::default();
    d.add_text(&"a".repeat(BUFFER_LENGTH * 2 + 5));
    assert_eq!(
        vec![BUFFER_LENGTH, BUFFER_LENGTH, 5],
        d.runs.iter().map(String::len).collect::<Vec<_>>()
    );

    // a run does not split a surrogate pair
    let mut d = Recording::default();
    let text = format!("{}😀b", "a".repeat(BUFFER_LENGTH - 1));
    d.add_text(&text);
    assert_eq!(2, d.runs.len());
    assert_eq!(BUFFER_LENGTH - 1, d.runs[0].len());
    assert_eq!("😀b", d.runs[1]);
}

#[test]
fn detector_defaults() {
    let mut d = Recording::default();
    assert!(!d.is_mixed_languages() && !d.is_short_text());
    d.set_mixed_languages(true);
    d.set_short_text(true);
    assert!(d.is_mixed_languages() && d.is_short_text());
    assert_eq!("en", d.detect_text("the cat").get_language());
    assert_eq!(1, d.resets);
    assert!(d.detect_all_text("le chat")[0].is_unknown());
    d.reset_with(None);
    assert_eq!(3, d.resets);
    assert!(d.has_model("en"));

    let msg = panic_msg(|| get_default_language_detector(Vec::new()));
    assert_eq!("No language detectors available", msg);
    let only = get_default_language_detector(vec![Box::new(Recording::default())]);
    assert!(only.class_name().ends_with("Recording"));
    assert_eq!(
        2,
        get_language_detectors(vec![
            Box::new(Recording::default()),
            Box::new(Recording::default())
        ])
        .len()
    );
}

#[test]
fn writer_and_handler() {
    let mut writer = LanguageWriter::new(Box::new(Recording::default()));
    writer.write_str("on the mat").unwrap();
    assert_eq!("en", writer.get_language().get_language());
    writer.reset();
    assert!(writer.get_language().is_unknown());

    let mut handler = LanguageHandler::new(Box::new(Recording::default()));
    handler.start_document().unwrap();
    handler.characters("le chat ").unwrap();
    assert!(handler.get_language().is_unknown());
    handler.characters("and the dog").unwrap();
    handler.end_document().unwrap();
    assert_eq!("en", handler.get_language().get_language());
    assert!(handler.get_detector().has_model("en"));
}
