// SPDX-License-Identifier: Apache-2.0

//! Ports of `org.apache.tika.parser.enricher.ContentEnricher`,
//! `TextRecognizer`, `EnrichingParser` and `TextRecognizerSelection`.

use std::sync::Arc;

use crate::parser::ParseContext;
use crate::parser::enricher::CompositeContentEnricher;
use crate::parser::inference::Engine;

/// `ContentEnricher`: a parser a container *invokes* on bytes it has
/// already parsed (OCR text for an image or a rendered page), rather than
/// one the composite parser dispatches to. A parser is one when its
/// [`as_content_enricher`](crate::parser::Parser::as_content_enricher)
/// returns it.
pub trait ContentEnricher: Engine {
    /// `parsesDocuments()`: whether the engine may also be dispatched to as
    /// an ordinary parser; false by default.
    fn parses_documents(&self) -> bool {
        false
    }
}

/// `TextRecognizer`: an enricher that produces the document's text (OCR),
/// as against an annotator (embedder, tagger, captioner). A parser is one
/// when its [`as_text_recognizer`](crate::parser::Parser::as_text_recognizer)
/// returns it.
pub trait TextRecognizer: ContentEnricher {
    /// `recognizesText(context)`: whether it recognizes text for this
    /// parse; true by default.
    fn recognizes_text(&self, _context: &ParseContext) -> bool {
        true
    }
}

/// `EnrichingParser`: a parser that invokes content enrichers; the
/// configured list is injected at load time.
pub trait EnrichingParser {
    /// `setContentEnrichers(contentEnrichers)`.
    fn set_content_enrichers(&mut self, content_enrichers: Option<Arc<CompositeContentEnricher>>);
}

/// `TextRecognizerSelection` (component `"text-recognizers"`): a request's
/// switch for the whole list. Enabled by default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextRecognizerSelection {
    enabled: bool,
}

impl Default for TextRecognizerSelection {
    fn default() -> Self {
        TextRecognizerSelection { enabled: true }
    }
}

impl TextRecognizerSelection {
    /// The component name, `@TikaComponent(name = "text-recognizers")`.
    pub const NAME: &'static str = "text-recognizers";

    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }
}
