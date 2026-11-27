// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.ToMarkdownContentHandler`.

use std::io;

use crate::error::TikaError;
use crate::java::io::{OutputStreamWriter, StringWriter, Writer};
use crate::java::{java_is_blank, java_is_space_char, java_is_whitespace, java_strip, java_trim};
use crate::sax::markdown::html_table_recorder::HtmlTableRecorder;
use crate::sax::markdown::node::{Kind, NodeId, Tree};
use crate::sax::markdown::render::render;
use crate::sax::{Attributes, ContentHandler, SaxResult};

/// Renders XHTML SAX events as GitHub-flavoured Markdown: headings,
/// paragraphs, lists, block quotes, code, emphasis, links, images, pipe
/// tables (HTML for a table with merged cells), math as `` $`…`$ ``;
/// `<script>` and `<style>` are dropped.
///
/// The events build a commonmark node tree, rendered at
/// [`end_document`](ContentHandler::end_document) (or by
/// [`as_string`](ContentHandler::as_string) before that, so an aborted
/// parse keeps its partial content).
pub struct ToMarkdownContentHandler<'a> {
    writer: Box<dyn Writer + 'a>,
    tree: Tree,
    stack: Vec<NodeId>,
    /// a paragraph opened to hold inline content in a block container
    implicit_paragraph: Option<NodeId>,
    inline_code: Option<NodeId>,
    inline_code_text: Option<String>,
    /// `<span class="math …">` TeX, kept verbatim
    math_text: Option<String>,
    math_span_depth: i32,
    raw_inline_open: Vec<NodeId>,
    code_block: Option<NodeId>,
    code_block_text: Option<String>,
    // the outermost table
    table_depth: i32,
    table_block: Option<NodeId>,
    table_body: Option<NodeId>,
    row_index: i32,
    in_header_row: bool,
    table_html: Option<HtmlTableRecorder>,
    table_needs_html: bool,
    /// text after a nested table's end, in the same outer cell, starts a
    /// new line
    break_after_nested_table: bool,
    suppress_depth: i32,
    finished: bool,
}

impl Default for ToMarkdownContentHandler<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> ToMarkdownContentHandler<'a> {
    /// `MAX_NESTING`: deeper elements are flattened into their parent.
    pub const MAX_NESTING: usize = 64;

    /// `new ToMarkdownContentHandler()`: into a string.
    pub fn new() -> Self {
        Self::with_writer(StringWriter::new())
    }

    /// `new ToMarkdownContentHandler(Writer)`.
    pub fn with_writer(writer: impl Writer + 'a) -> Self {
        ToMarkdownContentHandler {
            writer: Box::new(writer),
            tree: Tree::new(),
            stack: vec![Tree::DOCUMENT],
            implicit_paragraph: None,
            inline_code: None,
            inline_code_text: None,
            math_text: None,
            math_span_depth: 0,
            raw_inline_open: Vec::new(),
            code_block: None,
            code_block_text: None,
            table_depth: 0,
            table_block: None,
            table_body: None,
            row_index: 0,
            in_header_row: false,
            table_html: None,
            table_needs_html: false,
            break_after_nested_table: false,
            suppress_depth: 0,
            finished: false,
        }
    }

    /// `new ToMarkdownContentHandler(OutputStream, encoding)`.
    pub fn with_stream(stream: impl io::Write + 'a, encoding: &str) -> io::Result<Self> {
        Ok(Self::with_writer(OutputStreamWriter::new(
            stream, encoding,
        )?))
    }

    /// `writePartialContentIfUnfinished()`: render what there is, if
    /// `end_document` has not.
    pub fn write_partial_content_if_unfinished(&mut self) -> io::Result<()> {
        self.render_to_writer()
    }

    fn render_to_writer(&mut self) -> io::Result<()> {
        if self.finished {
            return Ok(());
        }
        let markdown = render(&self.tree, Tree::DOCUMENT);
        self.writer.write_str(&markdown)?;
        self.writer.flush()?;
        self.finished = true;
        Ok(())
    }

    // ---- tree construction ----

    fn top(&self) -> NodeId {
        *self.stack.last().expect("the document is never popped")
    }

    fn top_kind(&self) -> &Kind {
        self.tree.kind(self.top())
    }

    fn new_node(&mut self, kind: Kind) -> NodeId {
        self.tree.create(kind)
    }

    fn append(&mut self, kind: Kind) -> NodeId {
        let node = self.new_node(kind);
        let top = self.top();
        self.tree.append_child(top, node);
        node
    }

    fn open_block(&mut self, kind: Kind) -> NodeId {
        self.pop_to_block_host();
        let node = self.append(kind);
        self.stack.push(node);
        node
    }

    fn add_block_leaf(&mut self, kind: Kind) {
        self.pop_to_block_host();
        self.append(kind);
    }

    fn open_list_item(&mut self) {
        // an item of an open list always opens, or its text would be dropped
        let in_list = self.top_kind().is_list_block();
        if !in_list && self.flatten_at_cap() {
            return;
        }
        if !in_list {
            self.pop_to_block_host();
            let list = self.append(Kind::BulletList);
            self.stack.push(list);
        }
        let li = self.append(Kind::ListItem);
        self.stack.push(li);
    }

    fn open_inline(&mut self, kind: Kind) {
        self.ensure_inline_container();
        if self.flatten_at_cap() {
            return;
        }
        let node = self.append(kind);
        self.stack.push(node);
    }

    /// At the nesting cap the top is pushed again, so the matching end
    /// pops the duplicate and the content flows into the open node.
    fn flatten_at_cap(&mut self) -> bool {
        if self.stack.len() < Self::MAX_NESTING {
            return false;
        }
        self.stack.push(self.top());
        true
    }

    fn top_is_duplicate(&self) -> bool {
        let n = self.stack.len();
        n >= 2 && self.stack[n - 1] == self.stack[n - 2]
    }

    /// `trimDelimited(node)`: a flattened emphasis' edge whitespace moved
    /// outside it (a delimiter run must not touch whitespace inside); an
    /// emptied node is dropped.
    fn trim_delimited(&mut self, node: NodeId) {
        while let Some(t) = self
            .tree
            .first_child(node)
            .filter(|&c| matches!(self.tree.kind(c), Kind::Text(_)))
        {
            let Kind::Text(lit) = self.tree.kind(t).clone() else {
                unreachable!()
            };
            let split = edge_whitespace(&lit, true);
            let rest = &lit[split..];
            if split > 0 {
                let ws = self.new_node(Kind::Text(lit[..split].to_string()));
                self.tree.insert_before(node, ws);
            }
            if !rest.is_empty() {
                *self.tree.kind_mut(t) = Kind::Text(rest.to_string());
                break;
            }
            self.tree.unlink(t);
        }
        while let Some(t) = self
            .tree
            .last_child(node)
            .filter(|&c| matches!(self.tree.kind(c), Kind::Text(_)))
        {
            let Kind::Text(lit) = self.tree.kind(t).clone() else {
                unreachable!()
            };
            let split = lit.len() - edge_whitespace(&lit, false);
            let rest = &lit[..split];
            if split < lit.len() {
                let ws = self.new_node(Kind::Text(lit[split..].to_string()));
                self.tree.insert_after(node, ws);
            }
            if !rest.is_empty() {
                *self.tree.kind_mut(t) = Kind::Text(rest.to_string());
                break;
            }
            self.tree.unlink(t);
        }
        if self.tree.first_child(node).is_none() {
            self.tree.unlink(node);
        }
    }

    fn pop_one(&mut self) {
        let popped = self.stack.pop();
        if popped.is_some() && popped == self.implicit_paragraph && Some(self.top()) != popped {
            self.implicit_paragraph = None;
        }
    }

    fn pop(&mut self) {
        if self.stack.len() > 1 {
            self.pop_one();
        }
    }

    fn pop_to_block_host(&mut self) {
        while self.stack.len() > 1 && !can_host_blocks(self.top_kind()) {
            self.pop_one();
        }
    }

    fn ensure_inline_container(&mut self) {
        if can_host_blocks(self.top_kind()) {
            let p = self.append(Kind::Paragraph);
            self.stack.push(p);
            self.implicit_paragraph = Some(p);
        }
    }

    fn close_implicit_paragraph(&mut self) {
        if self.implicit_paragraph.is_some()
            && Some(self.top()) == self.implicit_paragraph
            && !self.top_is_duplicate()
        {
            self.stack.pop();
            self.implicit_paragraph = None;
        }
    }

    fn start_table(&mut self) {
        self.table_depth += 1;
        if self.table_depth == 1 {
            self.pop_to_block_host();
            self.table_block = Some(self.append(Kind::TableBlock));
            self.table_body = None;
            self.row_index = 0;
        }
    }

    fn record_table_start(&mut self, name: &str, atts: &Attributes) {
        if name == "table" {
            if self.table_depth == 0 {
                self.table_html = Some(HtmlTableRecorder::new());
                self.table_needs_html = false;
            }
        } else if self.table_html.is_some()
            && (name == "td" || name == "th")
            && HtmlTableRecorder::is_spanned(atts)
        {
            self.table_needs_html = true;
        }
        if let Some(recorder) = &mut self.table_html {
            recorder.start(name, atts);
        }
    }

    fn end_table(&mut self) {
        if self.table_depth == 1 {
            if self.table_needs_html
                && let (Some(recorder), Some(table)) = (&self.table_html, self.table_block)
            {
                let html = recorder.html();
                self.replace_with_html(table, html);
            }
            self.table_html = None;
            self.table_block = None;
            self.table_body = None;
        }
        self.table_depth = (self.table_depth - 1).max(0);
    }

    fn separate_nested(&mut self, line_break: bool) {
        if self.table_depth >= 2 {
            self.separate_in_cell(line_break);
        }
    }

    fn separate_in_cell(&mut self, line_break: bool) {
        if !self.in_table_cell() {
            return;
        }
        if self.tree.last_child(self.top()).is_none() || self.at_line_start() {
            return;
        }
        self.append(if line_break {
            br_inline()
        } else {
            Kind::Text(" ".to_string())
        });
    }

    fn replace_with_html(&mut self, table: NodeId, html: String) {
        while self.stack.len() > 1 && self.is_within(self.top(), table) {
            self.pop();
        }
        let block = self.new_node(Kind::HtmlBlock(html));
        self.tree.insert_before(table, block);
        self.tree.unlink(table);
    }

    fn is_within(&self, n: NodeId, ancestor: NodeId) -> bool {
        let mut p = Some(n);
        while let Some(id) = p {
            if id == ancestor {
                return true;
            }
            p = self.tree.parent(id);
        }
        false
    }

    fn start_row(&mut self) {
        if self.table_depth != 1 {
            return;
        }
        let Some(table) = self.table_block else {
            return;
        };
        let row = self.new_node(Kind::TableRow);
        if self.row_index == 0 {
            let head = self.new_node(Kind::TableHead);
            self.tree.append_child(table, head);
            self.tree.append_child(head, row);
            self.in_header_row = true;
        } else {
            let body = match self.table_body {
                Some(b) => b,
                None => {
                    let b = self.new_node(Kind::TableBody);
                    self.tree.append_child(table, b);
                    self.table_body = Some(b);
                    b
                }
            };
            self.tree.append_child(body, row);
            self.in_header_row = false;
        }
        self.stack.push(row);
    }

    fn start_cell(&mut self, header: bool) {
        if self.table_depth != 1 || *self.top_kind() != Kind::TableRow {
            return;
        }
        let cell = self.append(Kind::TableCell(header || self.in_header_row));
        self.stack.push(cell);
    }

    fn in_table_cell(&self) -> bool {
        self.stack
            .iter()
            .any(|&n| matches!(self.tree.kind(n), Kind::TableCell(_)))
    }

    fn append_math(&mut self, tex: &str) {
        let collapsed = collapse_line_breaks(tex);
        let math = java_strip(&collapsed);
        if math.is_empty() {
            return;
        }
        self.ensure_inline_container();
        match strip_tex_delimiters(math) {
            Some(inner) if !java_is_blank(inner) => {
                let code = Kind::Code(java_strip(inner).to_string());
                self.append(Kind::Text("$".to_string()));
                self.append(code);
                self.append(Kind::Text("$".to_string()));
            }
            _ => {
                self.append(Kind::Text(math.to_string()));
            }
        }
    }

    fn close_raw_inline(&mut self, name: &str) {
        let Some(&open) = self.raw_inline_open.last() else {
            return;
        };
        if *self.tree.kind(open) != Kind::HtmlInline(format!("<{name}>")) {
            return;
        }
        self.raw_inline_open.pop();
        if self.tree.parent(open) == Some(self.top()) && !self.only_whitespace_after(open) {
            self.append(Kind::HtmlInline(format!("</{name}>")));
        } else {
            self.tree.unlink(open);
        }
    }

    fn only_whitespace_after(&self, node: NodeId) -> bool {
        let mut n = self.tree.next(node);
        while let Some(id) = n {
            match self.tree.kind(id) {
                Kind::Text(t) if java_is_blank(t) => {}
                _ => return false,
            }
            n = self.tree.next(id);
        }
        true
    }

    fn at_line_start(&self) -> bool {
        let top = self.top();
        match self.tree.last_child(top) {
            None => matches!(
                self.tree.kind(top),
                Kind::Paragraph | Kind::Heading(_) | Kind::TableCell(_)
            ),
            Some(last) => match self.tree.kind(last) {
                Kind::HardLineBreak => true,
                Kind::HtmlInline(l) => l == "<br>",
                _ => false,
            },
        }
    }

    /// The block-level and inline elements closed by `name`.
    fn close_element(&mut self) {
        self.close_implicit_paragraph();
        let popped = (self.stack.len() > 1).then(|| self.top());
        self.pop();
        // a flattened duplicate: the node is still open below
        if let Some(p) = popped
            && p != self.top()
            && matches!(
                self.tree.kind(p),
                Kind::Emphasis | Kind::StrongEmphasis | Kind::Strikethrough
            )
        {
            self.trim_delimited(p);
        }
    }
}

fn br_inline() -> Kind {
    Kind::HtmlInline("<br>".to_string())
}

/// `canHostBlocks`.
fn can_host_blocks(k: &Kind) -> bool {
    matches!(k, Kind::Document | Kind::BlockQuote | Kind::ListItem)
}

/// `isBlockContainer`.
fn is_block_container(k: &Kind) -> bool {
    can_host_blocks(k) || is_structural_only(k)
}

/// `isStructuralOnly`: where text is not a valid inline position.
fn is_structural_only(k: &Kind) -> bool {
    k.is_list_block()
        || matches!(
            k,
            Kind::TableBlock | Kind::TableHead | Kind::TableBody | Kind::TableRow
        )
}

/// `edgeWhitespace(s, leading)`, as a byte length.
fn edge_whitespace(s: &str, leading: bool) -> usize {
    let ws = |c: &char| java_is_whitespace(*c) || java_is_space_char(*c);
    if leading {
        s.chars().take_while(ws).map(char::len_utf8).sum()
    } else {
        s.chars().rev().take_while(ws).map(char::len_utf8).sum()
    }
}

fn strip_tex_delimiters(s: &str) -> Option<&str> {
    if s.len() >= 4 && s.starts_with("$$") && s.ends_with("$$") {
        return Some(&s[2..s.len() - 2]);
    }
    if s.len() >= 2 && s.starts_with('$') && s.ends_with('$') {
        return Some(&s[1..s.len() - 1]);
    }
    if s.len() >= 4
        && ((s.starts_with("\\(") && s.ends_with("\\)"))
            || (s.starts_with("\\[") && s.ends_with("\\]")))
    {
        return Some(&s[2..s.len() - 2]);
    }
    None
}

/// `isMathClass`: `math` and a mode (`inline` or `display`).
fn is_math_class(cls: Option<&str>) -> bool {
    let Some(cls) = cls else {
        return false;
    };
    let mut math = false;
    let mut mode = false;
    // Java: cls.trim().split("\\s+")
    for token in java_trim(cls).split([' ', '\t', '\n', '\u{0B}', '\u{0C}', '\r']) {
        match token {
            "math" => math = true,
            "inline" | "display" => mode = true,
            _ => {}
        }
    }
    math && mode
}

fn strip_leading_whitespace(s: &str) -> &str {
    s.trim_start_matches([' ', '\t', '\n', '\r', '\u{0C}'])
}

fn collapse_line_breaks(s: &str) -> String {
    s.replace(['\r', '\n'], " ")
}

fn normalize_line_endings(s: &str) -> String {
    if !s.contains('\r') {
        return s.to_string();
    }
    s.replace("\r\n", "\n").replace('\r', "\n")
}

fn with_trailing_newline(s: String) -> String {
    if s.is_empty() || s.ends_with('\n') {
        s
    } else {
        s + "\n"
    }
}

/// `localName(localName, qName)`: lower-cased, without a prefix.
fn local_name(local_name: &str, q_name: &str) -> String {
    if !local_name.is_empty() {
        return local_name.to_lowercase();
    }
    let name = q_name.split_once(':').map_or(q_name, |(_, n)| n);
    name.to_lowercase()
}

impl ContentHandler for ToMarkdownContentHandler<'_> {
    fn as_string(&self) -> String {
        if self.finished {
            return self.writer.content().unwrap_or_default();
        }
        // not finished (the parse failed mid-document): render what there
        // is, so partial content is not lost
        render(&self.tree, Tree::DOCUMENT)
    }

    fn start_element(
        &mut self,
        _uri: &str,
        local: &str,
        q_name: &str,
        atts: &Attributes,
    ) -> SaxResult {
        let name = local_name(local, q_name);
        if name == "script" || name == "style" {
            self.suppress_depth += 1;
            return Ok(());
        }
        if self.suppress_depth > 0 {
            return Ok(());
        }
        self.record_table_start(&name, atts);
        match name.as_str() {
            // block-level
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = name.as_bytes()[1] - b'0';
                self.open_block(Kind::Heading(level));
            }
            "p" => {
                self.open_block(Kind::Paragraph);
            }
            "blockquote" => {
                self.pop_to_block_host();
                if !self.flatten_at_cap() {
                    self.open_block(Kind::BlockQuote);
                }
            }
            "ul" => {
                self.pop_to_block_host();
                if !self.flatten_at_cap() {
                    self.open_block(Kind::BulletList);
                }
            }
            "ol" => {
                self.pop_to_block_host();
                if !self.flatten_at_cap() {
                    self.open_block(Kind::OrderedList);
                }
            }
            "li" => self.open_list_item(),
            "pre" => {
                self.pop_to_block_host();
                // no fence length: the renderer makes the fence longer than
                // any backtick run inside
                self.code_block = Some(self.append(Kind::FencedCodeBlock(String::new())));
                self.code_block_text = Some(String::new());
            }
            "hr" => self.add_block_leaf(Kind::ThematicBreak("---".to_string())),
            // a block boundary: adjacent divs separate
            "div" => self.pop_to_block_host(),
            "table" => self.start_table(),
            "tr" => {
                self.separate_nested(true);
                self.start_row();
            }
            "th" => {
                self.separate_nested(false);
                self.start_cell(true);
            }
            "td" => {
                self.separate_nested(false);
                self.start_cell(false);
            }
            "dt" => {
                let term = self.open_block(Kind::Paragraph);
                let bold = self.new_node(Kind::StrongEmphasis);
                self.tree.append_child(term, bold);
                self.stack.push(bold);
            }
            "dd" => {
                self.open_block(Kind::Paragraph);
                self.append(Kind::Text(": ".to_string()));
            }
            // inline-level
            "b" | "strong" => self.open_inline(Kind::StrongEmphasis),
            "i" | "em" => self.open_inline(Kind::Emphasis),
            "s" | "strike" | "del" => self.open_inline(Kind::Strikethrough),
            "a" => {
                let href = atts
                    .get_value_by_q_name("href")
                    .map(normalize_line_endings)
                    .unwrap_or_default();
                self.open_inline(Kind::Link(href));
            }
            "code" => {
                if self.code_block_text.is_none() {
                    self.ensure_inline_container();
                    self.inline_code = Some(self.append(Kind::Code(String::new())));
                    self.inline_code_text = Some(String::new());
                }
            }
            "br" => {
                self.ensure_inline_container();
                // a hard break would end a GFM table row
                let kind = if self.in_table_cell() {
                    br_inline()
                } else {
                    Kind::HardLineBreak
                };
                self.append(kind);
            }
            "span" => {
                if self.math_text.is_some() {
                    self.math_span_depth += 1;
                } else if self.code_block_text.is_none()
                    && self.inline_code_text.is_none()
                    && is_math_class(atts.get_value_by_q_name("class"))
                {
                    self.math_text = Some(String::new());
                    self.math_span_depth = 1;
                }
            }
            "sup" | "sub" => {
                if self.code_block_text.is_none()
                    && self.inline_code_text.is_none()
                    && self.math_text.is_none()
                {
                    self.ensure_inline_container();
                    let open = self.append(Kind::HtmlInline(format!("<{name}>")));
                    self.raw_inline_open.push(open);
                }
            }
            "img" => {
                self.ensure_inline_container();
                let src = normalize_line_endings(atts.get_value_by_q_name("src").unwrap_or(""));
                let img = self.append(Kind::Image(src));
                if let Some(alt) = atts.get_value_by_q_name("alt").filter(|a| !a.is_empty()) {
                    let text = self.new_node(Kind::Text(collapse_line_breaks(alt)));
                    self.tree.append_child(img, text);
                }
            }
            // html, head, body, title, meta, span, dl, thead, tbody…:
            // transparent; their inline children flow to the nearest
            // real container
            _ => {}
        }
        Ok(())
    }

    fn end_element(&mut self, _uri: &str, local: &str, q_name: &str) -> SaxResult {
        let name = local_name(local, q_name);
        if name == "script" || name == "style" {
            self.suppress_depth = (self.suppress_depth - 1).max(0);
            return Ok(());
        }
        if self.suppress_depth > 0 {
            return Ok(());
        }
        if let Some(recorder) = &mut self.table_html {
            recorder.end(&name);
        }
        match name.as_str() {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "blockquote" | "ul" | "ol" | "li"
            | "b" | "strong" | "i" | "em" | "s" | "strike" | "del" => self.close_element(),
            "a" => {
                self.close_implicit_paragraph();
                self.pop();
            }
            "dt" => {
                self.pop(); // StrongEmphasis
                self.pop(); // Paragraph
            }
            "dd" => self.pop(),
            "pre" => {
                if let (Some(block), Some(text)) =
                    (self.code_block.take(), self.code_block_text.take())
                {
                    *self.tree.kind_mut(block) =
                        Kind::FencedCodeBlock(with_trailing_newline(normalize_line_endings(&text)));
                }
            }
            "code" => {
                if let Some(code) = self.inline_code.take() {
                    // the literal is written raw: a line break would end the
                    // span's line
                    let text = self.inline_code_text.take().unwrap_or_default();
                    *self.tree.kind_mut(code) = Kind::Code(collapse_line_breaks(&text));
                }
            }
            "div" => self.close_implicit_paragraph(),
            "span" => {
                if self.math_text.is_some() {
                    self.math_span_depth -= 1;
                    if self.math_span_depth == 0 {
                        let tex = self.math_text.take().unwrap_or_default();
                        self.append_math(&tex);
                    }
                }
            }
            "sup" | "sub" => {
                if self.code_block_text.is_none()
                    && self.inline_code_text.is_none()
                    && self.math_text.is_none()
                {
                    self.close_raw_inline(&name);
                }
            }
            "table" => {
                self.break_after_nested_table = self.table_depth > 1;
                self.end_table();
            }
            "tr" => {
                if self.table_depth == 1 {
                    self.pop();
                    self.row_index += 1;
                }
            }
            "th" | "td" if self.table_depth == 1 => {
                self.pop();
                self.break_after_nested_table = false;
            }
            _ => {}
        }
        Ok(())
    }

    fn characters(&mut self, ch: &str) -> SaxResult {
        if self.suppress_depth > 0 {
            return Ok(());
        }
        if let Some(recorder) = &mut self.table_html {
            recorder.characters(ch);
        }
        if let Some(buffer) = [
            &mut self.code_block_text,
            &mut self.inline_code_text,
            &mut self.math_text,
        ]
        .into_iter()
        .flatten()
        .next()
        {
            buffer.push_str(ch);
            return Ok(());
        }
        if java_trim(ch).is_empty() {
            // between blocks dropped, within inline runs one space
            if !is_block_container(self.top_kind()) && !self.at_line_start() {
                self.append(Kind::Text(" ".to_string()));
            }
            return Ok(());
        }
        if is_structural_only(self.top_kind()) {
            // stray text in a list/table wrapper: no inline position
            return Ok(());
        }
        if self.break_after_nested_table {
            self.break_after_nested_table = false;
            self.separate_in_cell(true);
        }
        self.ensure_inline_container();
        let text = if self.at_line_start() {
            // insignificant in Markdown, and rendered as &#32;
            strip_leading_whitespace(ch)
        } else {
            ch
        };
        // newlines in prose would survive as line breaks
        self.append(Kind::Text(collapse_line_breaks(text)));
        Ok(())
    }

    fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
        self.characters(ch)
    }

    fn end_document(&mut self) -> SaxResult {
        self.render_to_writer()
            .map_err(|e| TikaError::sax("Error writing markdown").with_source(e))
    }
}
