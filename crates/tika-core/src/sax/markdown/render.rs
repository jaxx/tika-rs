// SPDX-License-Identifier: Apache-2.0

//! commonmark-java 0.32.0's `MarkdownRenderer` as Tika configures it: the
//! core renderer (`CoreMarkdownNodeRenderer`, with `MarkdownWriter`), the
//! GFM table and strikethrough renderers, and Tika's
//! `FastMarkdownTextRenderer` for text.

use super::node::{Kind, NodeId, Tree};

/// `AsciiMatcher`: a set of ASCII characters; nothing at or above 128
/// matches.
#[derive(Clone, Copy)]
pub(crate) struct AsciiMatcher([bool; 128]);

impl AsciiMatcher {
    fn of(chars: &str) -> Self {
        let mut set = [false; 128];
        for c in chars.chars() {
            set[c as usize] = true;
        }
        AsciiMatcher(set)
    }

    fn with(mut self, chars: &str) -> Self {
        for c in chars.chars() {
            self.0[c as usize] = true;
        }
        self
    }

    fn matches(&self, c: char) -> bool {
        (c as u32) < 128 && self.0[c as usize]
    }
}

/// The characters text escapes: the core's, plus the extensions' special
/// characters (`|` for tables, `~` for strikethrough).
fn text_escape() -> AsciiMatcher {
    AsciiMatcher::of("[]<>`*_&\n\\|~")
}

/// `MarkdownWriter`.
struct MarkdownWriter {
    buffer: String,
    block_separator: u8,
    last_char: char,
    at_line_start: bool,
    prefixes: Vec<String>,
    tight: Vec<bool>,
    raw_escapes: Vec<AsciiMatcher>,
}

impl MarkdownWriter {
    fn new() -> Self {
        MarkdownWriter {
            buffer: String::new(),
            block_separator: 0,
            last_char: '\0',
            at_line_start: true,
            prefixes: Vec::new(),
            tight: Vec::new(),
            raw_escapes: Vec::new(),
        }
    }

    fn raw(&mut self, s: &str) {
        self.flush_block_separator();
        self.write(s, None);
    }

    fn text(&mut self, s: &str, escape: Option<&AsciiMatcher>) {
        if s.is_empty() {
            return;
        }
        self.flush_block_separator();
        self.write(s, escape);
    }

    fn line(&mut self) {
        self.write_plain("\n");
        self.write_prefixes();
        self.at_line_start = true;
    }

    fn block(&mut self) {
        // tight is read now: it may change before the flush
        self.block_separator = if self.is_tight() { 1 } else { 2 };
        self.at_line_start = true;
    }

    fn push_prefix(&mut self, prefix: String) {
        self.prefixes.push(prefix);
    }

    fn write_prefix(&mut self, prefix: &str) {
        let tmp = self.at_line_start;
        self.raw(prefix);
        self.at_line_start = tmp;
    }

    fn pop_prefix(&mut self) {
        self.prefixes.pop();
    }

    fn push_tight(&mut self, tight: bool) {
        self.tight.push(tight);
    }

    fn pop_tight(&mut self) {
        self.tight.pop();
    }

    fn is_tight(&self) -> bool {
        self.tight.last().copied().unwrap_or(false)
    }

    fn write(&mut self, s: &str, escape: Option<&AsciiMatcher>) {
        if self.raw_escapes.is_empty() && escape.is_none() {
            self.buffer.push_str(s);
        } else {
            for c in s.chars() {
                let escaped = escape.is_some_and(|e| e.matches(c))
                    || self.raw_escapes.iter().any(|e| e.matches(c));
                if !escaped {
                    self.buffer.push(c);
                } else if c == '\n' {
                    // a newline cannot be backslash-escaped
                    self.buffer.push_str("&#10;");
                } else {
                    self.buffer.push('\\');
                    self.buffer.push(c);
                }
            }
        }
        if let Some(c) = s.chars().last() {
            self.last_char = c;
        }
        self.at_line_start = false;
    }

    /// The private `write(String)`: no escaping.
    fn write_plain(&mut self, s: &str) {
        self.buffer.push_str(s);
        if let Some(c) = s.chars().last() {
            self.last_char = c;
        }
        self.at_line_start = false;
    }

    fn write_prefixes(&mut self) {
        for i in 0..self.prefixes.len() {
            let prefix = std::mem::take(&mut self.prefixes[i]);
            self.write(&prefix, None);
            self.prefixes[i] = prefix;
        }
    }

    fn flush_block_separator(&mut self) {
        if self.block_separator != 0 {
            self.write_plain("\n");
            self.write_prefixes();
            if self.block_separator > 1 {
                self.write_plain("\n");
                self.write_prefixes();
            }
            self.block_separator = 0;
        }
    }
}

enum ListHolder {
    Bullet,
    Ordered(u32),
}

struct Renderer<'t> {
    tree: &'t Tree,
    writer: MarkdownWriter,
    lists: Vec<ListHolder>,
    text_escape: AsciiMatcher,
    heading_escape: AsciiMatcher,
    pipe: AsciiMatcher,
    /// the table renderer's columns (alignment is never set: their count)
    columns: usize,
    /// Text through commonmark's own `CoreMarkdownNodeRenderer`, for the
    /// differential tests.
    #[cfg(test)]
    stock_text: bool,
}

/// `MarkdownRenderer.render(node)`.
pub(crate) fn render(tree: &Tree, node: NodeId) -> String {
    render_with(tree, node, false)
}

/// `render` with commonmark's stock text renderer in place of
/// `FastMarkdownTextRenderer` (`FastMarkdownTextRendererTest`'s `STOCK`).
#[cfg(test)]
pub(crate) fn render_stock(tree: &Tree, node: NodeId) -> String {
    render_with(tree, node, true)
}

fn render_with(tree: &Tree, node: NodeId, #[allow(unused)] stock_text: bool) -> String {
    let text_escape = text_escape();
    let mut r = Renderer {
        tree,
        writer: MarkdownWriter::new(),
        lists: Vec::new(),
        text_escape,
        heading_escape: text_escape.with("#"),
        pipe: AsciiMatcher::of("|"),
        columns: 0,
        #[cfg(test)]
        stock_text,
    };
    r.render(node);
    r.writer.buffer
}

fn repeat(s: &str, n: usize) -> String {
    s.repeat(n)
}

/// `findMaxRunLength(needle, s)` for a one-character needle.
fn find_max_run_length(needle: char, s: &str) -> usize {
    let mut max = 0;
    let mut run = 0;
    for c in s.chars() {
        if c == needle {
            run += 1;
            max = max.max(run);
        } else {
            run = 0;
        }
    }
    max
}

/// `getLines(literal)`: split on `\n`, without the empty piece after a
/// final newline.
fn get_lines(literal: &str) -> Vec<&str> {
    let mut parts: Vec<&str> = literal.split('\n').collect();
    if parts.last() == Some(&"") {
        parts.pop();
    }
    parts
}

impl Renderer<'_> {
    fn render(&mut self, node: NodeId) {
        let kind = self.tree.kind(node).clone();
        match kind {
            Kind::Document => {
                self.children(node);
                self.writer.line();
            }
            Kind::ThematicBreak(literal) => {
                self.writer.raw(&literal);
                self.writer.block();
            }
            Kind::Heading(level) => self.heading(node, level),
            Kind::FencedCodeBlock(literal) => self.fenced_code_block(&literal),
            Kind::HtmlBlock(literal) => {
                let lines = get_lines(&literal);
                for (i, line) in lines.iter().enumerate() {
                    self.writer.raw(line);
                    if i != lines.len() - 1 {
                        self.writer.line();
                    }
                }
                self.writer.block();
            }
            Kind::Paragraph => {
                self.children(node);
                self.writer.block();
            }
            Kind::BlockQuote => {
                self.writer.write_prefix("> ");
                self.writer.push_prefix("> ".to_string());
                self.children(node);
                self.writer.pop_prefix();
                self.writer.block();
            }
            Kind::BulletList | Kind::OrderedList => {
                // both are built tight
                self.writer.push_tight(true);
                self.lists.push(if kind == Kind::BulletList {
                    ListHolder::Bullet
                } else {
                    ListHolder::Ordered(1)
                });
                self.children(node);
                self.lists.pop();
                self.writer.pop_tight();
                self.writer.block();
            }
            Kind::ListItem => self.list_item(node),
            Kind::Code(literal) => self.code(&literal),
            Kind::Emphasis => {
                // nested emphasis needs the other delimiter
                let delimiter = if self.writer.last_char == '*' {
                    "_"
                } else {
                    "*"
                };
                self.writer.raw(delimiter);
                self.children(node);
                self.writer.raw(delimiter);
            }
            Kind::StrongEmphasis => {
                self.writer.raw("**");
                self.children(node);
                self.writer.raw("**");
            }
            Kind::Strikethrough => {
                self.writer.raw("~~");
                self.children(node);
                self.writer.raw("~~");
            }
            Kind::Link(destination) => self.link_like(&destination, node, "["),
            Kind::Image(destination) => self.link_like(&destination, node, "!["),
            Kind::HtmlInline(literal) => self.writer.raw(&literal),
            Kind::HardLineBreak => {
                self.writer.raw("  ");
                self.writer.line();
            }
            Kind::SoftLineBreak => self.writer.line(),
            #[cfg(test)]
            Kind::Text(literal) if self.stock_text => self.stock_text(node, &literal),
            Kind::Text(literal) => self.text(node, &literal),
            Kind::TableBlock => {
                self.columns = 0;
                self.writer.push_tight(true);
                self.children(node);
                self.writer.pop_tight();
                self.writer.block();
            }
            Kind::TableHead => {
                self.children(node);
                for _ in 0..self.columns {
                    self.writer.raw("|");
                    self.writer.raw("---");
                }
                self.writer.raw("|");
                self.writer.block();
            }
            Kind::TableBody => self.children(node),
            Kind::TableRow => {
                self.children(node);
                self.writer.raw("|");
                self.writer.block();
            }
            Kind::TableCell(_) => {
                if self
                    .tree
                    .parent(node)
                    .and_then(|p| self.tree.parent(p))
                    .is_some_and(|g| *self.tree.kind(g) == Kind::TableHead)
                {
                    self.columns += 1;
                }
                self.writer.raw("|");
                self.writer.raw_escapes.push(self.pipe);
                self.children(node);
                self.writer.raw_escapes.pop();
            }
        }
    }

    fn children(&mut self, node: NodeId) {
        let mut child = self.tree.first_child(node);
        while let Some(c) = child {
            let next = self.tree.next(c);
            self.render(c);
            child = next;
        }
    }

    /// `LineBreakVisitor`: a hard or soft break anywhere below.
    fn has_line_break(&self, node: NodeId) -> bool {
        self.tree.children(node).into_iter().any(|c| {
            matches!(self.tree.kind(c), Kind::HardLineBreak | Kind::SoftLineBreak)
                || self.has_line_break(c)
        })
    }

    fn heading(&mut self, node: NodeId, level: u8) {
        if level <= 2 && self.has_line_break(node) {
            // Setext: several lines, levels 1 and 2 only
            self.children(node);
            self.writer.line();
            self.writer.raw(if level == 1 { "===" } else { "---" });
            self.writer.block();
            return;
        }
        for _ in 0..level {
            self.writer.raw("#");
        }
        self.writer.raw(" ");
        self.children(node);
        self.writer.block();
    }

    fn fenced_code_block(&mut self, literal: &str) {
        let length = (find_max_run_length('`', literal) + 1).max(3);
        let fence = repeat("`", length);
        self.writer.raw(&fence);
        self.writer.line();
        if !literal.is_empty() {
            for line in get_lines(literal) {
                self.writer.raw(line);
                self.writer.line();
            }
        }
        self.writer.raw(&fence);
        self.writer.block();
    }

    fn list_item(&mut self, node: NodeId) {
        let marker = match self.lists.last_mut() {
            Some(ListHolder::Bullet) => "-".to_string(),
            Some(ListHolder::Ordered(number)) => {
                let m = format!("{number}.");
                *number += 1;
                m
            }
            None => panic!("Unknown list holder type: null"),
        };
        let spaces = " ";
        self.writer.write_prefix(&marker);
        self.writer.write_prefix(spaces);
        self.writer
            .push_prefix(repeat(" ", marker.chars().count() + spaces.len()));
        if self.tree.first_child(node).is_none() {
            self.writer.block();
        } else {
            self.children(node);
        }
        self.writer.pop_prefix();
    }

    fn code(&mut self, literal: &str) {
        // one more backtick than the longest run inside
        let backticks = find_max_run_length('`', literal);
        for _ in 0..=backticks {
            self.writer.raw("`");
        }
        let add_space = literal.starts_with('`')
            || literal.ends_with('`')
            || (literal.starts_with(' ')
                && literal.ends_with(' ')
                && literal.chars().any(|c| c != ' '));
        if add_space {
            self.writer.raw(" ");
        }
        self.writer.raw(literal);
        if add_space {
            self.writer.raw(" ");
        }
        for _ in 0..=backticks {
            self.writer.raw("`");
        }
    }

    fn link_like(&mut self, destination: &str, node: NodeId, opener: &str) {
        let needs_angle = AsciiMatcher::of(" ()<>\n\\");
        let destination_escape = AsciiMatcher::of("<>\n\\&");
        self.writer.raw(opener);
        self.children(node);
        self.writer.raw("]");
        self.writer.raw("(");
        if destination.chars().any(|c| needs_angle.matches(c)) {
            self.writer.raw("<");
            self.writer.text(destination, Some(&destination_escape));
            self.writer.raw(">");
        } else {
            self.writer.text(destination, Some(&destination_escape));
        }
        self.writer.raw(")");
    }

    fn in_table_cell(&self, node: NodeId) -> bool {
        let mut p = self.tree.parent(node);
        while let Some(id) = p {
            if matches!(self.tree.kind(id), Kind::TableCell(_)) {
                return true;
            }
            p = self.tree.parent(id);
        }
        false
    }

    /// `FastMarkdownTextRenderer.render`: the core's line-start escapes
    /// (plus `+`), then the text escaped span by span.
    fn text(&mut self, node: NodeId, literal: &str) {
        let mut literal = literal;
        if self.writer.at_line_start
            && let Some(c) = literal.chars().next()
        {
            match c {
                '-' | '#' | '+' => {
                    self.writer.raw(&format!("\\{c}"));
                    literal = &literal[1..];
                }
                '=' => {
                    // unless it is the first line of the block
                    if self.tree.prev(node).is_some() {
                        self.writer.raw("\\=");
                        literal = &literal[1..];
                    }
                }
                '0'..='9' => {
                    // an ordered-list marker: ^([0-9]{1,9})([.)])
                    let digits = literal.bytes().take_while(u8::is_ascii_digit).count();
                    if digits <= 9
                        && let Some(d @ (b'.' | b')')) = literal.as_bytes().get(digits).copied()
                    {
                        self.writer.raw(&literal[..digits]);
                        self.writer.raw(&format!("\\{}", d as char));
                        literal = &literal[digits + 1..];
                    }
                }
                '\t' => {
                    self.writer.raw("&#9;");
                    literal = &literal[1..];
                }
                ' ' => {
                    self.writer.raw("&#32;");
                    literal = &literal[1..];
                }
                _ => {}
            }
        }
        let in_heading = self
            .tree
            .parent(node)
            .is_some_and(|p| matches!(self.tree.kind(p), Kind::Heading(_)));
        let escape = if in_heading {
            self.heading_escape
        } else {
            self.text_escape
        };
        let bang_before_link = literal.ends_with('!')
            && self
                .tree
                .next(node)
                .is_some_and(|n| matches!(self.tree.kind(n), Kind::Link(_)));
        let body = if bang_before_link {
            &literal[..literal.len() - 1]
        } else {
            literal
        };
        if self.in_table_cell(node) {
            // the writer carries a raw escape here: hand-made escapes
            // would be escaped again by raw()
            self.writer.text(body, Some(&escape));
        } else {
            self.write_spanned(body, &escape);
        }
        if bang_before_link {
            self.writer.raw("\\!");
        }
    }

    /// commonmark 0.32.0 `CoreMarkdownNodeRenderer.visit(Text)`: as
    /// [`Self::text`] but no `+` escape, and the text goes through
    /// `writer.text` character by character.
    #[cfg(test)]
    fn stock_text(&mut self, node: NodeId, literal: &str) {
        let mut literal = literal;
        if self.writer.at_line_start
            && let Some(c) = literal.chars().next()
        {
            match c {
                '-' | '#' => {
                    self.writer.raw(&format!("\\{c}"));
                    literal = &literal[1..];
                }
                '=' => {
                    if self.tree.prev(node).is_some() {
                        self.writer.raw("\\=");
                        literal = &literal[1..];
                    }
                }
                '0'..='9' => {
                    let digits = literal.bytes().take_while(u8::is_ascii_digit).count();
                    if digits <= 9
                        && let Some(d @ (b'.' | b')')) = literal.as_bytes().get(digits).copied()
                    {
                        self.writer.raw(&literal[..digits]);
                        self.writer.raw(&format!("\\{}", d as char));
                        literal = &literal[digits + 1..];
                    }
                }
                '\t' => {
                    self.writer.raw("&#9;");
                    literal = &literal[1..];
                }
                ' ' => {
                    self.writer.raw("&#32;");
                    literal = &literal[1..];
                }
                _ => {}
            }
        }
        let in_heading = self
            .tree
            .parent(node)
            .is_some_and(|p| matches!(self.tree.kind(p), Kind::Heading(_)));
        let escape = if in_heading {
            self.heading_escape
        } else {
            self.text_escape
        };
        if literal.ends_with('!')
            && self
                .tree
                .next(node)
                .is_some_and(|n| matches!(self.tree.kind(n), Kind::Link(_)))
        {
            self.writer
                .text(&literal[..literal.len() - 1], Some(&escape));
            self.writer.raw("\\!");
        } else {
            self.writer.text(literal, Some(&escape));
        }
    }

    /// `writeSpanned`: unescaped runs and escapes, each through `raw`.
    fn write_spanned(&mut self, s: &str, escape: &AsciiMatcher) {
        if s.is_empty() {
            return;
        }
        let mut start = 0;
        for (i, c) in s.char_indices() {
            if escape.matches(c) {
                if i > start {
                    self.writer.raw(&s[start..i]);
                }
                if c == '\n' {
                    self.writer.raw("&#10;");
                } else {
                    self.writer.raw(&format!("\\{c}"));
                }
                start = i + c.len_utf8();
            }
        }
        if start < s.len() {
            self.writer.raw(&s[start..]);
        }
    }
}
