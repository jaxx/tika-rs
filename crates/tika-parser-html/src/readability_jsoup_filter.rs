// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.html.ReadabilityJsoupFilter`.

use std::panic::{AssertUnwindSafe, catch_unwind};

use tika_core::error::TikaError;
use tika_core::metadata::{Metadata, Property, http_headers, readability_metadata as rm};
use tika_core::parser::{ParseContext, ParseRecord};
use tika_jsoup::{Document, NodeId, NodeKind};
use tika_readability::{Readability, ReadabilityOptions, is_probably_readerable};

use crate::JsoupFilter;

/// `ReadabilityJsoupFilter` (`readability-jsoup-filter`): replaces the body
/// with the main content found by Mozilla's Readability algorithm
/// ([`tika_readability`]); the head, and so the HTML metadata, is
/// untouched. Readability returns a best attempt for nearly any page, so by
/// default it runs only where `isProbablyReaderable` says the page is an
/// article, as Firefox does. Otherwise, or when nothing is found, a limit
/// is hit, or Readability fails, the document is emitted whole.
/// [`rm::STATUS`] records which.
#[derive(Debug, Clone)]
pub struct ReadabilityJsoupFilter {
    max_elements: usize,
    max_text_scanned: u64,
    char_threshold: usize,
    keep_classes: bool,
    require_readerable: bool,
}

impl ReadabilityJsoupFilter {
    // Cost grows with elements x nesting depth; these bound the worst
    // inputs found to ~3s.
    pub const DEFAULT_MAX_ELEMENTS: usize = 20_000;
    pub const DEFAULT_MAX_TEXT_SCANNED: u64 = 50_000_000;

    pub fn new() -> Self {
        ReadabilityJsoupFilter {
            max_elements: Self::DEFAULT_MAX_ELEMENTS,
            max_text_scanned: Self::DEFAULT_MAX_TEXT_SCANNED,
            char_threshold: ReadabilityOptions::DEFAULT_CHAR_THRESHOLD,
            keep_classes: false,
            require_readerable: true,
        }
    }

    pub fn get_max_elements(&self) -> usize {
        self.max_elements
    }

    /// Documents with more elements are emitted whole. Must be positive:
    /// panics on 0 (Java's `IllegalArgumentException`).
    pub fn set_max_elements(&mut self, max_elements: usize) {
        assert!(max_elements > 0, "maxElements must be > 0");
        self.max_elements = max_elements;
    }

    pub fn get_max_text_scanned(&self) -> u64 {
        self.max_text_scanned
    }

    /// Characters of text Readability may read across its passes before
    /// giving up. Must be positive: panics on 0 (Java's
    /// `IllegalArgumentException`).
    pub fn set_max_text_scanned(&mut self, max_text_scanned: u64) {
        assert!(max_text_scanned > 0, "maxTextScanned must be > 0");
        self.max_text_scanned = max_text_scanned;
    }

    pub fn get_char_threshold(&self) -> usize {
        self.char_threshold
    }

    /// Fewest characters an attempt must yield before Readability relaxes
    /// its rules and retries.
    pub fn set_char_threshold(&mut self, char_threshold: usize) {
        self.char_threshold = char_threshold;
    }

    pub fn is_require_readerable(&self) -> bool {
        self.require_readerable
    }

    /// Run Readability only on pages `isProbablyReaderable` accepts.
    /// Default true.
    pub fn set_require_readerable(&mut self, require_readerable: bool) {
        self.require_readerable = require_readerable;
    }

    pub fn is_keep_classes(&self) -> bool {
        self.keep_classes
    }

    pub fn set_keep_classes(&mut self, keep_classes: bool) {
        self.keep_classes = keep_classes;
    }
}

impl Default for ReadabilityJsoupFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl JsoupFilter for ReadabilityJsoupFilter {
    fn filter(
        &self,
        mut document: Document,
        metadata: &mut Metadata,
        context: &ParseContext,
    ) -> Document {
        let mut working = document.clone();
        remove_comments(&mut working, Document::ROOT);
        let readerable = is_probably_readerable(&working);
        metadata.set_bool(&rm::READERABLE, readerable);
        if self.require_readerable && !readerable {
            metadata.set(&rm::STATUS, rm::STATUS_NOT_READERABLE);
            return document;
        }
        let options = ReadabilityOptions::new()
            .max_elems_to_parse(self.max_elements)
            .max_text_scanned(self.max_text_scanned)
            .char_threshold(self.char_threshold)
            .keep_classes(self.keep_classes)
            .document_uri(metadata.get(&*http_headers::CONTENT_LOCATION));
        // Java catches any RuntimeException: here, a panic
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            Readability::with_options(&mut working, &options).parse()
        }));
        let article = match outcome {
            Ok(Ok(Some(article))) => article,
            Ok(Ok(None)) => {
                metadata.set(&rm::STATUS, rm::STATUS_NO_ARTICLE);
                return document;
            }
            Ok(Err(_limit)) => {
                metadata.set(&rm::STATUS, rm::STATUS_LIMIT);
                return document;
            }
            Err(panic) => {
                metadata.set(&rm::STATUS, rm::STATUS_ERROR);
                if let Some(record) = context.get::<ParseRecord>() {
                    record.add_warning(&format!(
                        "readability failed: {}",
                        TikaError::from_panic(panic.as_ref()).java_to_string()
                    ));
                }
                return document;
            }
        };
        metadata.set(&rm::STATUS, rm::STATUS_EXTRACTED);
        set_if_present(metadata, &rm::TITLE, article.title());
        set_if_present(metadata, &rm::BYLINE, article.byline());
        set_if_present(metadata, &rm::EXCERPT, article.excerpt());
        set_if_present(metadata, &rm::SITE_NAME, article.site_name());
        set_if_present(metadata, &rm::PUBLISHED_TIME, article.published_time());
        set_if_present(metadata, &rm::LANG, article.lang());
        set_if_present(metadata, &rm::DIR, article.dir());
        if let Some(body) = document.body() {
            document.empty(body);
            let content = document.import(article.document(), article.content());
            document.append_child(body, content);
        }
        document
    }
}

fn set_if_present(metadata: &mut Metadata, p: &Property, v: Option<&str>) {
    if let Some(v) = v
        && !v.is_empty()
    {
        metadata.set(p, v);
    }
}

// a comment splits a phrasing run, so a paragraph broken by one is cut
// mid-sentence
fn remove_comments(doc: &mut Document, root: NodeId) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        for child in doc.children(node).to_vec() {
            if matches!(doc.node(child).kind, NodeKind::Comment(_)) {
                doc.remove(child);
            } else {
                stack.push(child);
            }
        }
    }
}
