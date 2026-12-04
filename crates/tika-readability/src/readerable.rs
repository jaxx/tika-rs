// SPDX-License-Identifier: Apache-2.0

//! Port of `Readerable.java` (Readability-readerable.js): decides, without
//! running Readability, whether a document probably has an article in it.
//! Read-only on the document.

use std::collections::HashSet;

use tika_jsoup::{Document, NodeId};

use crate::dom::{self, by_tag, is};
use crate::js_compat::trim;
use crate::readability::{OK_MAYBE_ITS_A_CANDIDATE, UNLIKELY_CANDIDATES, utf16_len};

pub const DEFAULT_MIN_CONTENT_LENGTH: usize = 140;
pub const DEFAULT_MIN_SCORE: f64 = 20.0;

/// The default visibility check.
pub fn is_node_visible(doc: &Document, node: NodeId) -> bool {
    dom::style(doc, node, "display") != "none"
        && !doc.has_attr(node, "hidden")
        // check for "fallback-image" so that wikimedia math images are
        // displayed
        && (!doc.has_attr(node, "aria-hidden")
            || doc.attr(node, "aria-hidden") != "true"
            || doc.attr(node, "class").contains("fallback-image"))
}

/// Whether we suspect [`crate::Readability::parse`] will return an
/// article, with the default thresholds.
pub fn is_probably_readerable(doc: &Document) -> bool {
    is_probably_readerable_with(
        doc,
        DEFAULT_MIN_CONTENT_LENGTH,
        DEFAULT_MIN_SCORE,
        &is_node_visible,
    )
}

/// Whether we suspect [`crate::Readability::parse`] will return an
/// article.
pub fn is_probably_readerable_with(
    doc: &Document,
    min_content_length: usize,
    min_score: f64,
    visibility_checker: &dyn Fn(&Document, NodeId) -> bool,
) -> bool {
    let mut nodes = by_tag(doc, Document::ROOT, &["p", "pre", "article"]);
    // Get <div> nodes which have <br> node(s) and append them into the
    // `nodes` variable. Some articles' DOM structures might look like
    // <div>Sentences<br><br>Sentences<br></div>
    let mut seen: HashSet<NodeId> = nodes.iter().copied().collect();
    for br in by_tag(doc, Document::ROOT, &["br"]) {
        if let Some(parent) = doc.parent(br)
            && is(doc, parent, "div")
            && seen.insert(parent)
        {
            nodes.push(parent);
        }
    }
    let mut score = 0.0;
    for node in nodes {
        if !visibility_checker(doc, node) {
            continue;
        }
        let match_string = format!("{} {}", doc.attr(node, "class"), doc.attr(node, "id"));
        if UNLIKELY_CANDIDATES.is_match(&match_string)
            && !OK_MAYBE_ITS_A_CANDIDATE.is_match(&match_string)
        {
            continue;
        }
        if is(doc, node, "p") && has_li_ancestor(doc, node) {
            continue;
        }
        let text_content_length = utf16_len(trim(&dom::text_content(doc, node)));
        if text_content_length < min_content_length {
            continue;
        }
        score += ((text_content_length - min_content_length) as f64).sqrt();
        if score > min_score {
            return true;
        }
    }
    false
}

fn has_li_ancestor(doc: &Document, node: NodeId) -> bool {
    let mut p = doc.parent(node);
    while let Some(e) = p {
        if is(doc, e, "li") {
            return true;
        }
        p = doc.parent(e);
    }
    false
}
