// SPDX-License-Identifier: Apache-2.0

//! Port of `Dom.java`: W3C DOM semantics over jsoup where the two differ.

use tika_jsoup::{Document, NodeId, NodeKind};

use crate::js_compat::{lower, trim};

/// DOM nodeType 3: jsoup keeps script and style bodies as data nodes.
pub(crate) fn is_text(doc: &Document, n: NodeId) -> bool {
    doc.text(n).is_some()
}

/// An element (not the document) named `tag`.
pub(crate) fn is(doc: &Document, n: NodeId, tag: &str) -> bool {
    doc.element_name(n) == Some(tag)
}

/// `element.parentNode` is an element, not the document and not absent.
pub(crate) fn has_element_parent(doc: &Document, n: NodeId) -> bool {
    doc.parent(n).is_some_and(|p| doc.is_element(p))
}

/// DOM `textContent`: the text and script data of the descendants, never
/// comments.
pub(crate) fn text_content(doc: &Document, n: NodeId) -> String {
    match &doc.node(n).kind {
        NodeKind::Text(t) => return t.clone(),
        NodeKind::Comment(c) => return c.clone(),
        NodeKind::Element { .. } | NodeKind::Document => {}
        _ => return String::new(),
    }
    let mut out = String::new();
    let mut stack: Vec<NodeId> = doc.children(n).iter().rev().copied().collect();
    while let Some(c) = stack.pop() {
        if let Some(t) = doc.text(c) {
            out.push_str(t);
        }
        stack.extend(doc.children(c).iter().rev());
    }
    out
}

/// `querySelectorAll(tags)`: the descendants (not `root`) named one of
/// `tags`, in document order.
pub(crate) fn by_tag(doc: &Document, root: NodeId, tags: &[&str]) -> Vec<NodeId> {
    doc.elements_under(root)
        .into_iter()
        .filter(|&e| e != root && doc.element_name(e).is_some_and(|n| tags.contains(&n)))
        .collect()
}

/// The first descendant named `tag`.
pub(crate) fn first_by_tag(doc: &Document, root: NodeId, tag: &str) -> Option<NodeId> {
    doc.elements_under(root)
        .into_iter()
        .find(|&e| e != root && doc.element_name(e) == Some(tag))
}

/// `getAttribute`: `None` when absent.
pub(crate) fn attr<'d>(doc: &'d Document, e: NodeId, name: &str) -> Option<&'d str> {
    doc.has_attr(e, name).then(|| doc.attr(e, name))
}

/// `element.style.<prop>` for an inline style; empty when not declared.
pub(crate) fn style(doc: &Document, e: NodeId, prop: &str) -> String {
    let Some(style) = attr(doc, e, "style") else {
        return String::new();
    };
    let mut found = String::new();
    for decl in style.split(';') {
        let Some(colon) = decl.find(':') else {
            continue;
        };
        if lower(trim(&decl[..colon])) == prop {
            let mut v = lower(trim(&decl[colon + 1..]));
            if let Some(stripped) = v.strip_suffix("!important") {
                v = trim(stripped).to_string();
            }
            found = v;
        }
    }
    found
}
