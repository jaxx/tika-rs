// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.HtmlTableRecorder`: the outermost table as
//! compact HTML, for a table with merged cells, which a pipe table cannot
//! show.

use crate::java::{java_is_whitespace, java_trim};
use crate::sax::Attributes;

const KEPT: &[&str] = &[
    "table",
    "thead",
    "tbody",
    "tfoot",
    "tr",
    "th",
    "td",
    "caption",
    "p",
    "br",
    "ul",
    "ol",
    "li",
    "blockquote",
    "pre",
    "code",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "b",
    "strong",
    "i",
    "em",
    "s",
    "strike",
    "del",
    "sup",
    "sub",
    "a",
    "img",
];
const VOID: &[&str] = &["br", "img"];
const STRUCTURE: &[&str] = &[
    "table", "thead", "tbody", "tfoot", "tr", "th", "td", "caption",
];
const LINE_ENDS: &[&str] = &["table", "thead", "tbody", "tfoot", "tr", "caption"];
const SEPARATING: &[&str] = &["div", "dt", "dd", "dl", "section"];

#[derive(Debug)]
pub(crate) struct HtmlTableRecorder {
    html: String,
    pre_depth: i32,
    cell_depth: i32,
    pending_space: bool,
    space_suppressed: bool,
}

/// `v.trim().matches("[1-9][0-9]{0,3}") && !v.trim().equals("1")`.
fn is_span_value(v: &str) -> Option<&str> {
    let t = java_trim(v);
    let b = t.as_bytes();
    let ok = (1..=4).contains(&b.len())
        && (b'1'..=b'9').contains(&b[0])
        && b[1..].iter().all(u8::is_ascii_digit)
        && t != "1";
    ok.then_some(t)
}

impl HtmlTableRecorder {
    pub(crate) fn new() -> Self {
        HtmlTableRecorder {
            html: String::new(),
            pre_depth: 0,
            cell_depth: 0,
            pending_space: false,
            space_suppressed: true,
        }
    }

    pub(crate) fn start(&mut self, name: &str, atts: &Attributes) {
        if !KEPT.contains(&name) {
            return;
        }
        let structure = STRUCTURE.contains(&name);
        if structure {
            self.pending_space = false;
        } else {
            self.flush_space();
        }
        self.html.push('<');
        self.html.push_str(name);
        match name {
            "th" | "td" => {
                self.span(atts, "colspan");
                self.span(atts, "rowspan");
            }
            "a" => self.attr(atts, "href"),
            "img" => {
                self.attr(atts, "src");
                self.attr(atts, "alt");
            }
            _ => {}
        }
        self.html.push('>');
        self.space_suppressed = structure;
        if name == "pre" {
            self.pre_depth += 1;
        } else if name == "td" || name == "th" {
            self.cell_depth += 1;
        }
    }

    pub(crate) fn end(&mut self, name: &str) {
        if SEPARATING.contains(&name) {
            self.pending_space = true;
            return;
        }
        if !KEPT.contains(&name) || VOID.contains(&name) {
            return;
        }
        if name == "pre" {
            self.pre_depth = (self.pre_depth - 1).max(0);
        } else if name == "td" || name == "th" {
            self.cell_depth = (self.cell_depth - 1).max(0);
        }
        let structure = STRUCTURE.contains(&name);
        if structure {
            self.pending_space = false;
        }
        self.html.push_str("</");
        self.html.push_str(name);
        self.html.push('>');
        self.space_suppressed = structure;
        // inside a cell a newline would be cell text
        if self.cell_depth == 0 && LINE_ENDS.contains(&name) {
            self.html.push('\n');
        }
    }

    pub(crate) fn characters(&mut self, ch: &str) {
        for c in ch.chars() {
            if self.pre_depth > 0 {
                if c == '\n' {
                    self.html.push_str("&#10;");
                } else if c != '\r' {
                    self.escape(c);
                }
                continue;
            }
            if java_is_whitespace(c) {
                self.pending_space = true;
                continue;
            }
            self.flush_space();
            self.escape(c);
            self.space_suppressed = false;
        }
    }

    /// `html()`: without trailing newlines.
    pub(crate) fn html(&self) -> String {
        self.html.trim_end_matches('\n').to_string()
    }

    fn flush_space(&mut self) {
        if self.pending_space && !self.space_suppressed {
            self.html.push(' ');
        }
        self.pending_space = false;
    }

    fn span(&mut self, atts: &Attributes, name: &str) {
        if let Some(v) = atts.get_value_by_q_name(name).and_then(is_span_value) {
            self.html.push_str(&format!(" {name}=\"{v}\""));
        }
    }

    fn attr(&mut self, atts: &Attributes, name: &str) {
        let Some(v) = atts.get_value_by_q_name(name).filter(|v| !v.is_empty()) else {
            return;
        };
        self.html.push_str(&format!(" {name}=\""));
        for c in v.chars() {
            match c {
                '"' => self.html.push_str("&quot;"),
                '\n' | '\r' => self.html.push(' '),
                _ => self.escape(c),
            }
        }
        self.html.push('"');
    }

    fn escape(&mut self, c: char) {
        match c {
            '&' => self.html.push_str("&amp;"),
            '<' => self.html.push_str("&lt;"),
            '>' => self.html.push_str("&gt;"),
            _ => self.html.push(c),
        }
    }

    /// `isSpanned(atts)`: a `colspan` or `rowspan` above 1.
    pub(crate) fn is_spanned(atts: &Attributes) -> bool {
        ["colspan", "rowspan"].iter().any(|n| {
            atts.get_value_by_q_name(n)
                .and_then(is_span_value)
                .is_some()
        })
    }
}
