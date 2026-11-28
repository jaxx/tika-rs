// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.language.translate`: `Translator`,
//! `DefaultTranslator` and `EmptyTranslator`.

use std::sync::Arc;

use crate::error::TikaError;
use crate::utils::compare_utils::compare_class_name;

/// `Translator`: translates text between languages.
pub trait Translator: Send + Sync {
    /// `translate(text, sourceLanguage, targetLanguage)`: the
    /// translation, or the text itself when translation is unavailable;
    /// `None` where Java returns `null` ([`EmptyTranslator`]).
    fn translate(
        &self,
        text: &str,
        source_language: &str,
        target_language: &str,
    ) -> Result<Option<String>, TikaError>;

    /// `translate(text, targetLanguage)`: detecting the source language.
    fn translate_to(&self, text: &str, target_language: &str) -> Result<Option<String>, TikaError>;

    /// `isAvailable()`: whether it can probably translate now.
    fn is_available(&self) -> bool;

    /// Java `getClass().getName()`: orders the loaded translators.
    fn class_name(&self) -> &'static str {
        std::any::type_name::<Self>()
    }
}

/// `DefaultTranslator`: the first available of the translators Java's
/// `ServiceLoader` would find, which the caller passes; tika-core has
/// none.
#[derive(Clone, Default)]
pub struct DefaultTranslator {
    translators: Vec<Arc<dyn Translator>>,
}

const DEFAULT_TRANSLATOR: &str = "org.apache.tika.language.translate.DefaultTranslator";

impl DefaultTranslator {
    /// `new DefaultTranslator()`, with nothing loaded.
    pub fn new() -> Self {
        Self::default()
    }

    /// `new DefaultTranslator(loader)`: these translators, ordered by
    /// class name with Tika's own last.
    pub fn with_translators(mut translators: Vec<Arc<dyn Translator>>) -> Self {
        translators.sort_by(|a, b| compare_class_name(a.class_name(), b.class_name()));
        DefaultTranslator { translators }
    }

    /// `getTranslators()`.
    pub fn get_translators(&self) -> &[Arc<dyn Translator>] {
        &self.translators
    }

    /// `getTranslator()`: the first available one, skipping any
    /// `DefaultTranslator`.
    pub fn get_translator(&self) -> Option<&Arc<dyn Translator>> {
        self.translators
            .iter()
            .filter(|t| t.class_name() != DEFAULT_TRANSLATOR)
            .find(|t| t.is_available())
    }

    fn first(&self) -> Result<&Arc<dyn Translator>, TikaError> {
        self.get_translator()
            .ok_or_else(|| TikaError::tika("No translators currently available"))
    }
}

impl Translator for DefaultTranslator {
    fn translate(
        &self,
        text: &str,
        source_language: &str,
        target_language: &str,
    ) -> Result<Option<String>, TikaError> {
        self.first()?
            .translate(text, source_language, target_language)
    }

    fn translate_to(&self, text: &str, target_language: &str) -> Result<Option<String>, TikaError> {
        self.first()?.translate_to(text, target_language)
    }

    fn is_available(&self) -> bool {
        self.get_translator().is_some()
    }

    fn class_name(&self) -> &'static str {
        DEFAULT_TRANSLATOR
    }
}

/// `EmptyTranslator`: always available, never translates (`None`).
#[derive(Debug, Clone, Copy, Default)]
pub struct EmptyTranslator;

impl Translator for EmptyTranslator {
    fn translate(
        &self,
        _text: &str,
        _source: &str,
        _target: &str,
    ) -> Result<Option<String>, TikaError> {
        Ok(None)
    }

    fn translate_to(&self, _text: &str, _target: &str) -> Result<Option<String>, TikaError> {
        Ok(None)
    }

    fn is_available(&self) -> bool {
        true
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.language.translate.EmptyTranslator"
    }
}
