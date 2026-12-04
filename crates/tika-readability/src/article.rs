// SPDX-License-Identifier: Apache-2.0

//! Port of `Article.java`: what [`crate::Readability::parse`] returns.

use tika_jsoup::{Document, NodeId};

/// The extracted article. Any field but the content may be `None`.
///
/// Java's `content` is a detached wrapper element owned by a holder
/// document; here the holder is [`Article::document`] and the wrapper is
/// [`Article::content`] in it. Its single child is
/// `<div id="readability-page-1" class="page">`.
#[derive(Debug, Clone)]
pub struct Article {
    pub(crate) title: Option<String>,
    pub(crate) byline: Option<String>,
    pub(crate) dir: Option<String>,
    pub(crate) lang: Option<String>,
    pub(crate) document: Document,
    pub(crate) content: NodeId,
    pub(crate) text_content: String,
    pub(crate) excerpt: Option<String>,
    pub(crate) site_name: Option<String>,
    pub(crate) published_time: Option<String>,
}

impl Article {
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    pub fn byline(&self) -> Option<&str> {
        self.byline.as_deref()
    }

    pub fn dir(&self) -> Option<&str> {
        self.dir.as_deref()
    }

    pub fn lang(&self) -> Option<&str> {
        self.lang.as_deref()
    }

    /// The document that holds [`Self::content`].
    pub fn document(&self) -> &Document {
        &self.document
    }

    /// The wrapper element in [`Self::document`].
    pub fn content(&self) -> NodeId {
        self.content
    }

    /// The `content` Readability.js returns: the wrapper's inner HTML.
    pub fn content_html(&self) -> String {
        self.document.html(self.content)
    }

    pub fn text_content(&self) -> &str {
        &self.text_content
    }

    pub fn excerpt(&self) -> Option<&str> {
        self.excerpt.as_deref()
    }

    pub fn site_name(&self) -> Option<&str> {
        self.site_name.as_deref()
    }

    pub fn published_time(&self) -> Option<&str> {
        self.published_time.as_deref()
    }

    /// The text's length in UTF-16 units (Java's `String.length()`).
    pub fn length(&self) -> usize {
        self.text_content.encode_utf16().count()
    }
}
