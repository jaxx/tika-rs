// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.language.detect`: `LanguageDetector`,
//! `LanguageResult`, `LanguageConfidence`, `LanguageNames`,
//! `LanguageWriter` and `LanguageHandler`.

use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::java::io::Writer;
use crate::java::locale::{Locale, LocaleBuilder};
use crate::parser::ParseContext;
use crate::sax::{ContentHandler, WriteOutContentHandler};
use crate::utils::compare_utils::compare_class_name;

/// `LanguageConfidence`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LanguageConfidence {
    High,
    Medium,
    Low,
    /// no language detected
    None,
}

impl LanguageConfidence {
    /// `name()`.
    pub fn name(self) -> &'static str {
        match self {
            LanguageConfidence::High => "HIGH",
            LanguageConfidence::Medium => "MEDIUM",
            LanguageConfidence::Low => "LOW",
            LanguageConfidence::None => "NONE",
        }
    }
}

impl fmt::Display for LanguageConfidence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Java `String.split(regex)` on a literal: trailing empty strings are
/// dropped, and an empty string is one empty piece.
fn java_split(s: &str, separator: char) -> Vec<&str> {
    if s.is_empty() {
        return vec![""];
    }
    let mut parts: Vec<&str> = s.split(separator).collect();
    while parts.last().is_some_and(|p| p.is_empty()) {
        parts.pop();
    }
    parts
}

/// Java `String.equalsIgnoreCase`: char by char, by upper then lower
/// case.
fn java_equals_ignore_case(a: &str, b: &str) -> bool {
    let (a, b): (Vec<u16>, Vec<u16>) = (a.encode_utf16().collect(), b.encode_utf16().collect());
    a.len() == b.len()
        && a.iter().zip(&b).all(|(&x, &y)| {
            if x == y {
                return true;
            }
            let (Some(x), Some(y)) = (char::from_u32(x.into()), char::from_u32(y.into())) else {
                return false;
            };
            let upper = |c: char| c.to_uppercase().next().unwrap_or(c);
            let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
            upper(x) == upper(y) || lower(upper(x)) == lower(upper(y))
        })
}

/// `LanguageResult`: a detected language and how sure the detector is.
#[derive(Debug, Clone, PartialEq)]
pub struct LanguageResult {
    language: String,
    confidence: LanguageConfidence,
    raw_score: f32,
    confidence_score: f32,
}

impl LanguageResult {
    /// `NULL`: no language detected.
    pub fn null() -> LanguageResult {
        LanguageResult::new("", LanguageConfidence::None, 0.0)
    }

    /// `new LanguageResult(language, confidence, rawScore)`: the
    /// confidence score is the raw score.
    pub fn new(language: &str, confidence: LanguageConfidence, raw_score: f32) -> Self {
        Self::with_confidence_score(language, confidence, raw_score, raw_score)
    }

    /// `new LanguageResult(language, confidence, rawScore,
    /// confidenceScore)`.
    pub fn with_confidence_score(
        language: &str,
        confidence: LanguageConfidence,
        raw_score: f32,
        confidence_score: f32,
    ) -> Self {
        LanguageResult {
            language: language.to_string(),
            confidence,
            raw_score,
            confidence_score,
        }
    }

    /// `getLanguage()`: the ISO 639-1 code, maybe with a country.
    pub fn get_language(&self) -> &str {
        &self.language
    }

    pub fn get_raw_score(&self) -> f32 {
        self.raw_score
    }

    /// `getConfidenceScore()`: 0 to 1, comparable across detectors.
    pub fn get_confidence_score(&self) -> f32 {
        self.confidence_score
    }

    pub fn get_confidence(&self) -> LanguageConfidence {
        self.confidence
    }

    /// `isReasonablyCertain()`: high confidence.
    pub fn is_reasonably_certain(&self) -> bool {
        self.confidence == LanguageConfidence::High
    }

    /// `isUnknown()`.
    pub fn is_unknown(&self) -> bool {
        self.confidence == LanguageConfidence::None
    }

    /// `isLanguage(language)`: whether the tags match as far as both go,
    /// ignoring case: `zh` matches `zh-CN`, `zh-CN` does not match
    /// `zh-TW`.
    pub fn is_language(&self, language: &str) -> bool {
        let target = java_split(language, '-');
        let result = java_split(&self.language, '-');
        target
            .iter()
            .zip(&result)
            .all(|(t, r)| java_equals_ignore_case(t, r))
    }
}

impl fmt::Display for LanguageResult {
    /// `toString()`: `language: CONFIDENCE (rawScore)`, the score with six
    /// decimals (Java `%f`, `Locale.US`).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let score = f64::from(self.raw_score);
        let score = if score.is_nan() {
            "NaN".to_string()
        } else if score.is_infinite() {
            if score > 0.0 { "Infinity" } else { "-Infinity" }.to_string()
        } else {
            format!("{score:.6}")
        };
        write!(f, "{}: {} ({score})", self.language, self.confidence)
    }
}

/// `BUFFER_LENGTH`: long text is added in runs of this many characters
/// until the detector has enough.
pub const BUFFER_LENGTH: usize = 4096;

/// The settings Java keeps in `LanguageDetector`'s protected fields.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LanguageDetectorSettings {
    /// `mixedLanguages`: the text is a mix of languages.
    pub mixed_languages: bool,
    /// `shortText`: the text is short (under about 100 characters).
    pub short_text: bool,
}

/// `LanguageDetector`: accumulates text, then names its language.
///
/// Java's abstract class keeps `mixedLanguages` and `shortText` in fields;
/// an implementation here holds a [`LanguageDetectorSettings`].
pub trait LanguageDetector: Send {
    fn settings(&self) -> &LanguageDetectorSettings;

    fn settings_mut(&mut self) -> &mut LanguageDetectorSettings;

    fn is_mixed_languages(&self) -> bool {
        self.settings().mixed_languages
    }

    fn set_mixed_languages(&mut self, mixed_languages: bool) {
        self.settings_mut().mixed_languages = mixed_languages;
    }

    fn is_short_text(&self) -> bool {
        self.settings().short_text
    }

    fn set_short_text(&mut self, short_text: bool) {
        self.settings_mut().short_text = short_text;
    }

    /// `loadModels()`: (re)loads every model; after the settings, before
    /// any text.
    fn load_models(&mut self) -> io::Result<()>;

    /// `loadModels(languages)`: (re)loads these models (ISO 639-1 codes,
    /// maybe with `-<country>`).
    fn load_models_for(&mut self, languages: &BTreeSet<String>) -> io::Result<()>;

    /// `hasModel(language)`.
    fn has_model(&self, language: &str) -> bool;

    /// `setPriors(languageProbabilities)`: a-priori probabilities, a hint.
    fn set_priors(&mut self, language_probabilities: &HashMap<String, f32>) -> io::Result<()>;

    /// `reset()`: forget the current document's text.
    fn reset(&mut self);

    /// `reset(context)`: [`reset`](Self::reset), with per-document
    /// settings from the context where a detector has any.
    fn reset_with(&mut self, _context: Option<&ParseContext>) {
        self.reset();
    }

    /// `addText(cbuf, off, len)`: a run of text, with a word break
    /// implied before and after it.
    fn add_text_run(&mut self, text: &str);

    /// `addText(text)`: short text at once; text of
    /// [`BUFFER_LENGTH`] UTF-16 units or more in runs of that length,
    /// until [`has_enough_text`](Self::has_enough_text). A run does not
    /// split a surrogate pair (Java's runs may), so it can be one unit
    /// shorter.
    fn add_text(&mut self, text: &str) {
        let len = text.encode_utf16().count();
        if len < BUFFER_LENGTH {
            self.add_text_run(text);
            return;
        }
        let mut rest = text;
        while !self.has_enough_text() && !rest.is_empty() {
            let mut units = 0;
            let mut end = rest.len();
            for (i, c) in rest.char_indices() {
                if units + c.len_utf16() > BUFFER_LENGTH {
                    end = i;
                    break;
                }
                units += c.len_utf16();
            }
            self.add_text_run(&rest[..end]);
            rest = &rest[end..];
        }
    }

    /// `hasEnoughText()`: whether more text would not help; false by
    /// default.
    fn has_enough_text(&self) -> bool {
        false
    }

    /// `detectAll()`: the languages with at least medium confidence, most
    /// confident first; at least one, maybe of confidence `NONE`.
    fn detect_all(&self) -> Vec<LanguageResult>;

    /// `detect()`: the most confident language. Panics if
    /// [`detect_all`](Self::detect_all) gave none (Java's
    /// `IndexOutOfBoundsException`).
    fn detect(&self) -> LanguageResult {
        self.detect_all()
            .into_iter()
            .next()
            .expect("Index 0 out of bounds for length 0")
    }

    /// `detectAll(text)`: reset, add the text, detect.
    fn detect_all_text(&mut self, text: &str) -> Vec<LanguageResult> {
        self.reset();
        self.add_text(text);
        self.detect_all()
    }

    /// `detect(text)`: reset, add the text, detect.
    fn detect_text(&mut self, text: &str) -> LanguageResult {
        self.reset();
        self.add_text(text);
        self.detect()
    }

    /// Java `getClass().getName()`: orders the loaded detectors.
    fn class_name(&self) -> &'static str {
        std::any::type_name::<Self>()
    }
}

/// `getLanguageDetectors(loader)`: the detectors Java's `ServiceLoader`
/// would find, which the caller passes, ordered by class name with Tika's
/// own last.
pub fn get_language_detectors(
    mut detectors: Vec<Box<dyn LanguageDetector>>,
) -> Vec<Box<dyn LanguageDetector>> {
    detectors.sort_by(|a, b| compare_class_name(a.class_name(), b.class_name()));
    detectors
}

/// `getDefaultLanguageDetector()`: the first of
/// [`get_language_detectors`]. Panics when there is none (Java's
/// `IllegalStateException`).
pub fn get_default_language_detector(
    detectors: Vec<Box<dyn LanguageDetector>>,
) -> Box<dyn LanguageDetector> {
    get_language_detectors(detectors)
        .into_iter()
        .next()
        .expect("No language detectors available")
}

/// `LanguageNames`: BCP 47 language tags, through Java's `Locale`.
pub mod language_names {
    use super::{Locale, LocaleBuilder};

    /// `makeName(language, script, region)`: the language tag. Panics on
    /// an ill-formed part (Java's `IllformedLocaleException`).
    pub fn make_name(language: Option<&str>, script: Option<&str>, region: Option<&str>) -> String {
        let mut builder = LocaleBuilder::new();
        let built = builder
            .set_language(language)
            .and_then(|b| b.set_script(script))
            .and_then(|b| b.set_region(region))
            .unwrap_or_else(|e| panic!("{e}"));
        built.build().to_language_tag()
    }

    /// `normalizeName(languageTag)`: `Locale.forLanguageTag(tag)
    /// .toLanguageTag()`.
    pub fn normalize_name(language_tag: &str) -> String {
        Locale::for_language_tag(language_tag).to_language_tag()
    }

    /// `isMacroLanguage(languageTag)`: always false, as Java (a TODO
    /// there).
    pub fn is_macro_language(_language_tag: &str) -> bool {
        false
    }

    /// `hasMacroLanguage(languageTag)`: always false, as Java.
    pub fn has_macro_language(_language_tag: &str) -> bool {
        false
    }

    /// `getMacroLanguage(languageTag)`: the tag itself, as Java.
    pub fn get_macro_language(language_tag: &str) -> &str {
        language_tag
    }

    /// `equals(languageTagA, languageTagB)`: the two tags parse to equal
    /// locales.
    pub fn equals(language_tag_a: &str, language_tag_b: &str) -> bool {
        Locale::for_language_tag(language_tag_a) == Locale::for_language_tag(language_tag_b)
    }
}

/// A detector shared between a [`LanguageWriter`] and whoever reads its
/// result (Java shares the object).
pub type SharedLanguageDetector = Arc<Mutex<Box<dyn LanguageDetector>>>;

fn lock(detector: &SharedLanguageDetector) -> MutexGuard<'_, Box<dyn LanguageDetector>> {
    detector.lock().unwrap_or_else(|e| e.into_inner())
}

/// `LanguageWriter`: a writer that feeds what is written to a detector.
#[derive(Clone)]
pub struct LanguageWriter {
    detector: SharedLanguageDetector,
}

impl LanguageWriter {
    /// `new LanguageWriter(detector)`: resets it.
    pub fn new(detector: Box<dyn LanguageDetector>) -> Self {
        let detector = Arc::new(Mutex::new(detector));
        lock(&detector).reset();
        LanguageWriter { detector }
    }

    /// `getDetector()`: the detector, updated as text is written.
    pub fn get_detector(&self) -> MutexGuard<'_, Box<dyn LanguageDetector>> {
        lock(&self.detector)
    }

    /// `getLanguage()`: the language of what was written so far.
    pub fn get_language(&self) -> LanguageResult {
        lock(&self.detector).detect()
    }

    /// `reset()`.
    pub fn reset(&self) {
        lock(&self.detector).reset();
    }
}

impl Writer for LanguageWriter {
    fn write_str(&mut self, s: &str) -> io::Result<()> {
        lock(&self.detector).add_text_run(s);
        Ok(())
    }
}

/// `LanguageHandler`: a content handler that feeds all the character
/// content to a language detector (a `WriteOutContentHandler` over a
/// [`LanguageWriter`]).
///
/// Java's no-argument constructor uses the default detector its
/// `ServiceLoader` finds; here the caller gives the detector.
pub struct LanguageHandler {
    handler: WriteOutContentHandler<'static>,
    writer: LanguageWriter,
}

impl LanguageHandler {
    /// `new LanguageHandler(writer)`.
    pub fn with_writer(writer: LanguageWriter) -> Self {
        LanguageHandler {
            handler: WriteOutContentHandler::with_writer(writer.clone(), -1),
            writer,
        }
    }

    /// `new LanguageHandler(detector)`.
    pub fn new(detector: Box<dyn LanguageDetector>) -> Self {
        Self::with_writer(LanguageWriter::new(detector))
    }

    /// `getDetector()`.
    pub fn get_detector(&self) -> MutexGuard<'_, Box<dyn LanguageDetector>> {
        self.writer.get_detector()
    }

    /// `getLanguage()`: the language of the text handled so far.
    pub fn get_language(&self) -> LanguageResult {
        self.writer.get_language()
    }
}

impl ContentHandler for LanguageHandler {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut self.handler)
    }

    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(&self.handler)
    }
}
