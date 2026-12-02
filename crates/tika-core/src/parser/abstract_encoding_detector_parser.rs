// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.AbstractEncodingDetectorParser`.

use std::sync::{Arc, RwLock};

use crate::detect::{DefaultEncodingDetector, EncodingDetector};
use crate::parser::{ParseContext, Parser};

/// `AbstractEncodingDetectorParser`: the encoding detector a parser that
/// reads text through an `AutoDetectReader` uses. A parser holds one
/// (Java: extends the class). The context's detector wins; without one
/// in the context, the parser's own, by default a
/// [`DefaultEncodingDetector`] built on first use.
#[derive(Debug, Default)]
pub struct AbstractEncodingDetectorParser {
    encoding_detector: RwLock<Option<Arc<dyn EncodingDetector>>>,
}

impl Clone for AbstractEncodingDetectorParser {
    fn clone(&self) -> Self {
        AbstractEncodingDetectorParser {
            encoding_detector: RwLock::new(self.read().clone()),
        }
    }
}

impl AbstractEncodingDetectorParser {
    /// `AbstractEncodingDetectorParser()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `AbstractEncodingDetectorParser(encodingDetector)`.
    pub fn with_encoding_detector(encoding_detector: Arc<dyn EncodingDetector>) -> Self {
        AbstractEncodingDetectorParser {
            encoding_detector: RwLock::new(Some(encoding_detector)),
        }
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, Option<Arc<dyn EncodingDetector>>> {
        self.encoding_detector
            .read()
            .unwrap_or_else(|e| e.into_inner())
    }

    /// `getEncodingDetector(parseContext)`: the context's
    /// `Arc<dyn EncodingDetector>`, else [`get_encoding_detector`](Self::get_encoding_detector).
    pub fn get_encoding_detector_for(&self, context: &ParseContext) -> Arc<dyn EncodingDetector> {
        match context.get::<Arc<dyn EncodingDetector>>() {
            Some(d) => Arc::clone(d),
            None => self.get_encoding_detector(),
        }
    }

    /// `getEncodingDetector()`: built lazily.
    pub fn get_encoding_detector(&self) -> Arc<dyn EncodingDetector> {
        if let Some(d) = self.read().as_ref() {
            return Arc::clone(d);
        }
        let mut slot = self
            .encoding_detector
            .write()
            .unwrap_or_else(|e| e.into_inner());
        Arc::clone(slot.get_or_insert_with(|| Arc::new(DefaultEncodingDetector::new())))
    }

    /// `setEncodingDetector(encodingDetector)`.
    pub fn set_encoding_detector(&self, encoding_detector: Arc<dyn EncodingDetector>) {
        *self
            .encoding_detector
            .write()
            .unwrap_or_else(|e| e.into_inner()) = Some(encoding_detector);
    }
}

/// `ParserLoader.injectDependenciesRecursively` (its encoding-detector
/// half; Java's `DefaultParser.setEncodingDetector` is the same walk): sets
/// `encoding_detector` on every
/// [encoding-detector parser](Parser::as_encoding_detector_parser) in the
/// tree under `parser`, through composites' component parsers and
/// decorators' wrapped parsers.
pub fn inject_encoding_detector(
    parser: &dyn Parser,
    encoding_detector: &Arc<dyn EncodingDetector>,
) {
    if let Some(aedp) = parser.as_encoding_detector_parser() {
        aedp.set_encoding_detector(Arc::clone(encoding_detector));
    }
    if let Some(children) = parser.component_parsers() {
        for child in children {
            inject_encoding_detector(child.as_ref(), encoding_detector);
        }
    } else if let Some(wrapped) = parser.wrapped_parser() {
        inject_encoding_detector(wrapped.as_ref(), encoding_detector);
    }
}
