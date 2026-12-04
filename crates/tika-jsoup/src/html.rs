// SPDX-License-Identifier: Apache-2.0

//! jsoup 1.24's HTML serialization with pretty-printing off
//! (`outputSettings().prettyPrint(false)`, as Readability sets it), the
//! default `base` escape mode and UTF-8: `Node.outerHtml()` and
//! `Element.html()`. Checked against jsoup with
//! `tools/html/JsoupHtmlProbe.java`.

use html5ever::ns;

use crate::{Document, NodeId, NodeKind, VOID};

/// jsoup's `Attribute.booleanAttributes`: written as the bare name when
/// the value is empty or the name.
const BOOLEAN_ATTRIBUTES: &[&str] = &[
    "allowfullscreen",
    "async",
    "autofocus",
    "checked",
    "compact",
    "declare",
    "default",
    "defer",
    "disabled",
    "formnovalidate",
    "hidden",
    "inert",
    "ismap",
    "itemscope",
    "multiple",
    "muted",
    "nohref",
    "noresize",
    "noshade",
    "novalidate",
    "nowrap",
    "open",
    "readonly",
    "required",
    "reversed",
    "seamless",
    "selected",
    "sortable",
    "truespeed",
    "typemustmatch",
];

impl Document {
    /// `node.outerHtml()`; for the root, the whole document.
    pub fn outer_html(&self, id: NodeId) -> String {
        let mut out = String::new();
        if id == Self::ROOT {
            for &c in self.children(id) {
                self.write(&mut out, c);
            }
        } else {
            self.write(&mut out, id);
        }
        out
    }

    /// `element.html()`: the children's HTML.
    pub fn html(&self, id: NodeId) -> String {
        let mut out = String::new();
        for &c in self.children(id) {
            self.write(&mut out, c);
        }
        out
    }

    /// Writes `id` and its descendants (iteratively: documents nest deep).
    fn write(&self, out: &mut String, id: NodeId) {
        // (node, tail pending)
        let mut stack = vec![(id, false)];
        while let Some((n, tail)) = stack.pop() {
            if tail {
                if let Some(name) = self.tag_name(n) {
                    out.push_str("</");
                    out.push_str(name);
                    out.push('>');
                }
                continue;
            }
            match &self.node(n).kind {
                NodeKind::Document => {
                    stack.extend(self.children(n).iter().rev().map(|&c| (c, false)));
                }
                NodeKind::Doctype {
                    name,
                    public_id,
                    system_id,
                } => write_doctype(out, name, public_id, system_id),
                NodeKind::Text(t) => {
                    if self.is_data(n) {
                        out.push_str(t);
                    } else {
                        escape(out, t, false);
                    }
                }
                NodeKind::Comment(data) => {
                    out.push_str("<!--");
                    out.push_str(data);
                    out.push_str("-->");
                }
                NodeKind::ProcessingInstruction { data, .. } => {
                    out.push('<');
                    out.push_str(data);
                    out.push('>');
                }
                NodeKind::Element { name, attrs } => {
                    out.push('<');
                    out.push_str(&name.local);
                    for (k, v) in attrs {
                        write_attribute(out, k, v);
                    }
                    let empty = self.children(n).is_empty();
                    let void = name.ns == ns!(html) && VOID.contains(&&*name.local);
                    if empty && (void || self.self_closed.contains(name)) {
                        out.push_str(if void { ">" } else { " />" });
                        continue;
                    }
                    out.push('>');
                    // a leading line break the parser would drop is kept by
                    // writing one more
                    let keeps_break = name.ns == ns!(html)
                        && matches!(&*name.local, "pre" | "textarea" | "listing")
                        && self
                            .first_child(n)
                            .and_then(|c| self.text(c))
                            .is_some_and(|t| t.starts_with(['\n', '\r']));
                    if keeps_break {
                        out.push('\n');
                    }
                    stack.push((n, true));
                    stack.extend(self.children(n).iter().rev().map(|&c| (c, false)));
                }
            }
        }
    }

    fn tag_name(&self, id: NodeId) -> Option<&str> {
        match &self.node(id).kind {
            NodeKind::Element { name, .. } => Some(&name.local),
            _ => None,
        }
    }
}

/// `DocumentType.outerHtmlHead`: `<!doctype` without ids, else
/// `<!DOCTYPE`; blank parts are left out.
fn write_doctype(out: &mut String, name: &str, public_id: &str, system_id: &str) {
    let has = |s: &str| !s.chars().all(is_blank);
    let (public, system) = (has(public_id), has(system_id));
    out.push_str(if public || system {
        "<!DOCTYPE"
    } else {
        "<!doctype"
    });
    if has(name) {
        out.push(' ');
        out.push_str(name);
    }
    if !public_id.is_empty() {
        out.push_str(" PUBLIC");
    } else if !system_id.is_empty() {
        out.push_str(" SYSTEM");
    }
    if public {
        out.push_str(" \"");
        out.push_str(public_id);
        out.push('"');
    }
    if system {
        out.push_str(" \"");
        out.push_str(system_id);
        out.push('"');
    }
    out.push('>');
}

/// `StringUtil.isWhitespace`: the characters `isBlank` skips.
fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\u{0C}' | '\r')
}

/// An attribute in HTML syntax: an invalid name repaired (`_` for each run
/// of characters HTML does not allow) or left out, a boolean attribute
/// collapsed to its name.
fn write_attribute(out: &mut String, key: &str, value: &str) {
    let invalid =
        |c: char| matches!(c, '\0'..='\u{1F}' | '\u{7F}'..='\u{9F}' | ' ' | '"' | '\'' | '/' | '=');
    let mut key_out = String::with_capacity(key.len());
    let mut in_run = false;
    for c in key.chars() {
        if !invalid(c) {
            key_out.push(c);
        } else if !in_run {
            key_out.push('_');
        }
        in_run = invalid(c);
    }
    let key = key_out;
    if key.is_empty() {
        return;
    }
    out.push(' ');
    out.push_str(&key);
    let lower = key.to_lowercase();
    let collapse = (value.is_empty() || value.eq_ignore_ascii_case(&key))
        && BOOLEAN_ATTRIBUTES.binary_search(&lower.as_str()).is_ok();
    if collapse {
        return;
    }
    out.push_str("=\"");
    escape(out, value, true);
    out.push('"');
}

/// `Entities.escape` in `base` mode over UTF-8.
fn escape(out: &mut String, s: &str, in_attribute: bool) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '\u{A0}' => out.push_str("&nbsp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if in_attribute => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("&#x{:x};", c as u32));
            }
            c => out.push(c),
        }
    }
}
