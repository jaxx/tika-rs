// SPDX-License-Identifier: Apache-2.0

//! jsoup's document model built with html5ever: [`parse`] is
//! `Jsoup.parse` with Tika's tag set (what `JSoupParser` walks),
//! [`parse_with_base`] is `Jsoup.parse(html, baseUri)` with jsoup's
//! defaults. The tree has jsoup's navigation and mutation API (`tree.rs`)
//! and its serializer (`html.rs`).
//!
//! The tree is an arena of the node kinds jsoup has and Tika's
//! `TikaNodeFilter` tells apart (document, doctype, element, text, data,
//! comment, processing instruction). jsoup behaviours emulated around
//! html5ever include:
//! - a start tag written self-closed (`<div/>`) is an empty element when
//!   its name is in `self-closeable-tags.txt` (jsoup's `Tag.SelfClose`;
//!   the spec ignores the slash), done by sending an end tag after it;
//! - `<template>` content is the element's own children (jsoup has no
//!   separate template contents);
//! - CR LF and CR are kept in text (the spec's input preprocessing makes
//!   them LF).
//!
//! Where html5ever and jsoup still differ (see `porting-status.md`), the
//! tree is html5ever's.

use std::borrow::Cow;
use std::cell::{Cell, Ref, RefCell};

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{
    BufferQueue, Tag, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use html5ever::tree_builder::{
    ElementFlags, NodeOrText, QuirksMode, TreeBuilder, TreeBuilderOpts, TreeSink,
};
use html5ever::{Attribute, LocalName, QualName, ns};

mod html;
mod tree;

/// `self-closeable-tags.txt`: the tags whose self-closed start tag ends
/// the element.
const SELF_CLOSEABLE: &[&str] = &[
    "br", "img", "meta", "input", "link", "path", "a", "hr", "image", "col", "area", "param",
    "base", "td", "div", "p", "source", "option", "embed", "span", "tr", "script", "wbr", "li",
    "button", "iframe", "b", "i", "ul", "form", "textarea", "table", "select", "strong", "title",
];

/// The spec's void elements: html5ever already ends them.
const VOID: &[&str] = &[
    "area", "base", "basefont", "bgsound", "br", "col", "embed", "frame", "hr", "image", "img",
    "input", "keygen", "link", "meta", "param", "source", "track", "wbr",
];

/// The HTML elements whose text jsoup keeps as `DataNode`s (`Tag.Data`):
/// the raw-text elements.
pub const DATA_TAGS: &[&str] = &["script", "style", "xmp", "iframe", "noembed", "noframes"];

/// A node's index in its [`Document`].
pub type NodeId = usize;

/// A node, as jsoup's node classes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeKind {
    /// `Document` (`#document`)
    Document,
    /// `DocumentType` (`#doctype`)
    Doctype {
        name: String,
        public_id: String,
        system_id: String,
    },
    /// `Element`
    Element {
        name: QualName,
        attrs: Vec<(String, String)>,
    },
    /// `TextNode`; in `script` and `style`, jsoup's `DataNode`
    Text(String),
    /// `Comment` (`#comment`)
    Comment(String),
    /// `ProcessingInstruction` (`#processing-instruction`): jsoup's reading
    /// of a bogus comment `<?name attributes?>`
    ProcessingInstruction {
        name: String,
        attrs: Vec<(String, String)>,
        /// the comment's text (`?name attributes?`), which jsoup writes back
        data: String,
    },
}

/// A node and its place in the tree.
#[derive(Debug, Clone)]
pub struct Node {
    pub kind: NodeKind,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    /// a text node made in a raw-text element: jsoup's `DataNode` (it stays
    /// one when moved)
    data: bool,
    /// html5ever's flag, kept for the tree builder
    annotation_xml_integration_point: bool,
}

/// A parsed document; the root is node 0.
#[derive(Debug, Clone)]
pub struct Document {
    nodes: Vec<Node>,
    /// `Document.location()`: the base URI it was parsed with
    location: String,
    /// the foreign elements written self-closed (`<circle/>`): jsoup
    /// marks their `Tag`, shared by every element of that name, and
    /// serializes an empty one as `<circle />`
    self_closed: Vec<QualName>,
}

impl Document {
    /// The root (`#document`).
    pub const ROOT: NodeId = 0;

    /// The node `id`.
    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id]
    }

    /// `Element.normalName()` of an element: its lower-case local name.
    pub fn element_name(&self, id: NodeId) -> Option<&str> {
        match &self.nodes[id].kind {
            NodeKind::Element { name, .. } => Some(&name.local),
            _ => None,
        }
    }

    /// Whether `id` is jsoup's `DataNode`: text parsed in `script`, `style`
    /// or another raw-text element ([`DATA_TAGS`]).
    pub fn is_data(&self, id: NodeId) -> bool {
        self.nodes[id].data
    }

    /// `node.nodeName()`.
    pub fn node_name(&self, id: NodeId) -> String {
        match &self.nodes[id].kind {
            NodeKind::Document => "#document".into(),
            NodeKind::Doctype { .. } => "#doctype".into(),
            NodeKind::Element { name, .. } => name.local.to_string(),
            NodeKind::Text(_) => "#text".into(),
            NodeKind::Comment(_) => "#comment".into(),
            NodeKind::ProcessingInstruction { .. } => "#processing-instruction".into(),
        }
    }

    /// `node.attributes()`, in order: an element's attributes; a leaf
    /// node's value under its node name (jsoup keeps it there); a
    /// doctype's name, ids and `PUBLIC`/`SYSTEM` keyword.
    pub fn attributes(&self, id: NodeId) -> Vec<(String, String)> {
        match &self.nodes[id].kind {
            NodeKind::Document | NodeKind::Text(_) => Vec::new(),
            NodeKind::Element { attrs, .. } => attrs.clone(),
            NodeKind::Comment(data) => vec![("#comment".into(), data.clone())],
            NodeKind::ProcessingInstruction { attrs, .. } => attrs.clone(),
            NodeKind::Doctype {
                name,
                public_id,
                system_id,
            } => {
                let mut atts = vec![
                    ("#doctype".into(), name.clone()),
                    ("name".into(), name.clone()),
                    ("publicId".into(), public_id.clone()),
                    ("systemId".into(), system_id.clone()),
                ];
                if !public_id.is_empty() {
                    atts.push(("pubsyskey".into(), "PUBLIC".into()));
                } else if !system_id.is_empty() {
                    atts.push(("pubsyskey".into(), "SYSTEM".into()));
                }
                atts
            }
        }
    }

    /// The elements in document order (`getAllElements()`).
    pub fn all_elements(&self) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut stack = vec![Self::ROOT];
        while let Some(id) = stack.pop() {
            if matches!(self.nodes[id].kind, NodeKind::Element { .. }) {
                out.push(id);
            }
            stack.extend(self.nodes[id].children.iter().rev());
        }
        out
    }

    /// `Element.data()`: the text of `script` and `style` descendants and
    /// the comments.
    pub fn data(&self, id: NodeId) -> String {
        let mut out = String::new();
        for &c in &self.nodes[id].children {
            match &self.nodes[c].kind {
                NodeKind::Text(t) if self.is_data(c) => out.push_str(t),
                NodeKind::Comment(t) => out.push_str(t),
                NodeKind::Element { .. } => out.push_str(&self.data(c)),
                _ => {}
            }
        }
        out
    }

    /// `Element.attr(name)`: the value (the name matched ignoring case), or
    /// "".
    pub fn attr(&self, id: NodeId, name: &str) -> &str {
        match &self.nodes[id].kind {
            NodeKind::Element { attrs, .. } => attrs
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map_or("", |(_, v)| v.as_str()),
            _ => "",
        }
    }

    /// `Element.hasAttr(name)`.
    pub fn has_attr(&self, id: NodeId, name: &str) -> bool {
        match &self.nodes[id].kind {
            NodeKind::Element { attrs, .. } => {
                attrs.iter().any(|(k, _)| k.eq_ignore_ascii_case(name))
            }
            _ => false,
        }
    }

    /// `NodeTraversor.traverse`: `head` before a node's children, `tail`
    /// after, depth first; a `head` that returns false skips the
    /// children and the tail (`SKIP_ENTIRELY`). Stops at the first error.
    pub fn traverse<E>(
        &self,
        head: &mut dyn FnMut(&Self, NodeId) -> Result<bool, E>,
        tail: &mut dyn FnMut(&Self, NodeId) -> Result<(), E>,
    ) -> Result<(), E> {
        // (node, children entered)
        let mut stack = vec![(Self::ROOT, false)];
        while let Some((id, entered)) = stack.pop() {
            if entered {
                tail(self, id)?;
                continue;
            }
            if head(self, id)? {
                stack.push((id, true));
                stack.extend(self.nodes[id].children.iter().rev().map(|&c| (c, false)));
            }
        }
        Ok(())
    }
}

/// `Jsoup.parse(html, Parser.htmlParser().tagSet(SELF_CLOSEABLE_TAGS))`, as
/// `JSoupParser` parses (no base URI).
pub fn parse(html: &str) -> Document {
    parse_with(html, SELF_CLOSEABLE, "")
}

/// `Jsoup.parse(html, baseUri)`: jsoup's own tag set, where a self-closed
/// start tag of an HTML element is read as the spec reads it (a start
/// tag).
pub fn parse_with_base(html: &str, base_uri: &str) -> Document {
    parse_with(html, &[], base_uri)
}

fn parse_with(html: &str, self_closeable: &'static [&'static str], location: &str) -> Document {
    let tokenizer = Tokenizer::new(
        JsoupTokens {
            tree_builder: TreeBuilder::new(Sink::default(), tree_builder_opts()),
            self_closeable,
            noscript: RefCell::new(None),
            after: Cell::new(After::None),
            started: Cell::new(false),
            cr: Cell::new(None),
            after_pre: Cell::new(false),
        },
        TokenizerOpts {
            // jsoup keeps a leading U+FEFF of a string as text
            discard_bom: false,
            ..TokenizerOpts::default()
        },
    );
    let input = BufferQueue::default();
    let feed = |s: &str| {
        input.push_back(StrTendril::from_slice(s));
        while !matches!(tokenizer.feed(&input), html5ever::TokenizerResult::Done) {}
    };
    // jsoup keeps CR LF and CR in text; html5ever reads both as LF. Each CR
    // is fed alone, so the LF it gives in text is the one emitted while it
    // is read (html5ever then skips the LF of a CR LF)
    let mut rest = html;
    while let Some(i) = rest.find('\r') {
        feed(&rest[..i]);
        let cr = if rest[i + 1..].starts_with('\n') {
            "\r\n"
        } else {
            "\r"
        };
        tokenizer.sink.cr.set(Some(cr));
        feed("\r");
        tokenizer.sink.cr.set(None);
        rest = &rest[i + 1..];
    }
    feed(rest);
    tokenizer.end();
    let sink = &tokenizer.sink.tree_builder.sink;
    Document {
        nodes: sink.nodes.take(),
        location: location.to_string(),
        self_closed: sink.self_closed.take(),
    }
}

fn tree_builder_opts() -> TreeBuilderOpts {
    TreeBuilderOpts {
        // jsoup parses `noscript` content as markup
        scripting_enabled: false,
        ..TreeBuilderOpts::default()
    }
}

/// The tokens between html5ever's tokenizer and tree builder, adjusted to
/// jsoup's tree:
/// - a self-closed start tag of a non-void HTML element in
///   [`SELF_CLOSEABLE`] is followed by its end tag (and leaves the
///   tokenizer in the data state);
/// - the content of a `noscript` in the head, up to its end tag, is parsed
///   as body content into the `noscript` (jsoup keeps it there; the spec
///   ends the head at the first element that does not belong in it).
struct JsoupTokens {
    tree_builder: TreeBuilder<NodeId, Sink>,
    /// the HTML elements a self-closed start tag ends
    self_closeable: &'static [&'static str],
    /// the head `noscript` being filled
    noscript: RefCell<Option<Fragment>>,
    /// after `</body>` or `</html>`, until other content
    after: Cell<After>,
    /// past the spec's initial mode: a doctype or other content (not a
    /// comment or whitespace) came
    started: Cell<bool>,
    /// while a CR is fed: the line break it stands for in text
    cr: Cell<Option<&'static str>>,
    /// the last token was a `pre`, `listing` or `textarea` start tag
    after_pre: Cell<bool>,
}

/// A head `noscript`'s content, parsed by its own tree builder.
struct Fragment {
    tree_builder: TreeBuilder<NodeId, Sink>,
    /// the `noscript` in the document
    target: NodeId,
}

impl Fragment {
    fn new(target: NodeId) -> Self {
        let sink = Sink::default();
        let context = sink.create_element(html_name("body"), Vec::new(), ElementFlags::default());
        Fragment {
            tree_builder: TreeBuilder::new_for_fragment(sink, context, None, tree_builder_opts()),
            target,
        }
    }

    /// Ends the fragment and moves its nodes into `document`'s `noscript`.
    fn finish(self, document: &Sink) {
        self.tree_builder.end();
        for q in self.tree_builder.sink.self_closed.take() {
            if !document.self_closed.borrow().contains(&q) {
                document.self_closed.borrow_mut().push(q);
            }
        }
        let nodes = self.tree_builder.sink.nodes.into_inner();
        // the fragment's nodes are the children of the root `html`
        let root = nodes[Document::ROOT].children.iter().copied().find(
            |&c| matches!(&nodes[c].kind, NodeKind::Element { name, .. } if &*name.local == "html"),
        );
        for &c in root.map_or(&[][..], |r| &nodes[r].children[..]) {
            graft(document, &nodes, c, self.target);
        }
    }
}

/// Copies `nodes[id]` and its descendants under `parent` in `document`.
fn graft(document: &Sink, nodes: &[Node], id: NodeId, parent: NodeId) {
    let copy = document.add(nodes[id].kind.clone());
    let mut all = document.nodes.borrow_mut();
    all[copy].annotation_xml_integration_point = nodes[id].annotation_xml_integration_point;
    all[copy].data = nodes[id].data;
    drop(all);
    document.insert(parent, None, NodeOrText::AppendNode(copy));
    for &c in &nodes[id].children {
        graft(document, nodes, c, copy);
    }
}

fn is_tag(token: &Token, kind: TagKind, name: &str) -> bool {
    matches!(token, Token::TagToken(t) if t.kind == kind && &*t.name == name)
}

impl TokenSink for JsoupTokens {
    type Handle = NodeId;

    fn process_token(&self, token: Token, line_number: u64) -> TokenSinkResult<NodeId> {
        let token = match token {
            // a line break right after <pre>, <listing> or <textarea> stays an
            // LF, which the tree builder drops (jsoup drops it as well)
            Token::CharacterTokens(s)
                if s.ends_with('\n') && self.cr.get().is_some() && !self.after_pre.get() =>
            {
                let mut text = StrTendril::from_slice(&s[..s.len() - 1]);
                text.push_slice(self.cr.take().unwrap_or("\n"));
                Token::CharacterTokens(text)
            }
            token => token,
        };
        self.after_pre.set(matches!(&token, Token::TagToken(t)
            if t.kind == TagKind::StartTag && matches!(&*t.name, "pre" | "listing" | "textarea")));
        let mut noscript = self.noscript.borrow_mut();
        if let Some(fragment) = noscript.as_ref() {
            let ends =
                is_tag(&token, TagKind::EndTag, "noscript") || matches!(token, Token::EOFToken);
            if !ends {
                return self_closing(
                    &fragment.tree_builder,
                    token,
                    line_number,
                    self.self_closeable,
                );
            }
            noscript.take().unwrap().finish(&self.tree_builder.sink);
        }
        drop(noscript);
        // jsoup keeps the leading whitespace of a run there too
        let mut token = token;
        if let Token::CharacterTokens(s) = &token
            && let Some(parent) = self.whitespace_parent()
        {
            let n = s.len() - s.trim_start_matches(is_html_whitespace).len();
            if n > 0 {
                let rest = StrTendril::from_slice(&s[n..]);
                let leading = StrTendril::from_slice(&s[..n]);
                self.tree_builder
                    .sink
                    .insert(parent, None, NodeOrText::AppendText(leading));
                if rest.is_empty() {
                    return TokenSinkResult::Continue;
                }
                token = Token::CharacterTokens(rest);
            }
        }
        let whitespace =
            matches!(&token, Token::CharacterTokens(s) if s.chars().all(is_html_whitespace));
        if !whitespace && !matches!(token, Token::CommentToken(_) | Token::ParseError(_)) {
            self.started.set(true);
        }
        self.track_end(&token);
        let opens_noscript = is_tag(&token, TagKind::StartTag, "noscript");
        let before = self.tree_builder.sink.nodes.borrow().len();
        let result = self_closing(&self.tree_builder, token, line_number, self.self_closeable);
        if opens_noscript && let Some(target) = self.tree_builder.sink.head_noscript(before) {
            *self.noscript.borrow_mut() = Some(Fragment::new(target));
        }
        result
    }

    fn end(&self) {
        if let Some(fragment) = self.noscript.borrow_mut().take() {
            fragment.finish(&self.tree_builder.sink);
        }
        self.tree_builder.end();
    }

    fn adjusted_current_node_present_but_not_in_html_namespace(&self) -> bool {
        match self.noscript.borrow().as_ref() {
            Some(f) => f
                .tree_builder
                .adjusted_current_node_present_but_not_in_html_namespace(),
            None => self
                .tree_builder
                .adjusted_current_node_present_but_not_in_html_namespace(),
        }
    }
}

/// Sends `token` to `tree_builder`, ending a self-closed start tag of a
/// non-void HTML element in `self_closeable` with its end tag, and noting
/// the foreign elements written self-closed.
fn self_closing(
    tree_builder: &TreeBuilder<NodeId, Sink>,
    token: Token,
    line_number: u64,
    self_closeable: &[&str],
) -> TokenSinkResult<NodeId> {
    let Token::TagToken(tag) = token else {
        return tree_builder.process_token(token, line_number);
    };
    if tag.kind != TagKind::StartTag || !tag.self_closing {
        return tree_builder.process_token(Token::TagToken(tag), line_number);
    }
    let name = tag.name.clone();
    let before = tree_builder.sink.nodes.borrow().len();
    let result = tree_builder.process_token(Token::TagToken(tag), line_number);
    let created = tree_builder.sink.nodes.borrow()[before..]
        .iter()
        .find_map(|n| match &n.kind {
            // svg names come back case-adjusted (`foreignObject`)
            NodeKind::Element { name: q, .. } if q.local.eq_ignore_ascii_case(&name) => {
                Some(q.clone())
            }
            _ => None,
        });
    let Some(created) = created else {
        return result;
    };
    if created.ns != ns!(html) {
        // in foreign content the tree builder already honours the slash
        let mut seen = tree_builder.sink.self_closed.borrow_mut();
        if !seen.contains(&created) {
            seen.push(created);
        }
        return result;
    }
    // jsoup inserts a form through its own path, which keeps it open
    if !self_closeable.contains(&&*name) || VOID.contains(&&*name) || &*name == "form" {
        return result;
    }
    // the raw-text state a start tag asks for is not entered: the element
    // ends here
    let end = Tag {
        kind: TagKind::EndTag,
        name,
        self_closing: false,
        attrs: Vec::new(),
        had_duplicate_attributes: false,
    };
    let _ = tree_builder.process_token(Token::TagToken(end), line_number);
    TokenSinkResult::Continue
}

/// html5ever's tree sink over the arena.
struct Sink {
    nodes: RefCell<Vec<Node>>,
    quirks: Cell<QuirksMode>,
    self_closed: RefCell<Vec<QualName>>,
}

impl Default for Sink {
    fn default() -> Self {
        Sink {
            nodes: RefCell::new(vec![new_node(NodeKind::Document)]),
            quirks: Cell::new(QuirksMode::NoQuirks),
            self_closed: RefCell::new(Vec::new()),
        }
    }
}

fn new_node(kind: NodeKind) -> Node {
    Node {
        kind,
        parent: None,
        children: Vec::new(),
        data: false,
        annotation_xml_integration_point: false,
    }
}

/// An attribute's name as jsoup keeps it: `prefix:local` for the foreign
/// attributes html5ever splits (`xlink:href`).
fn attribute_name(name: &QualName) -> String {
    match &name.prefix {
        Some(p) if !p.is_empty() => format!("{p}:{}", name.local),
        _ => name.local.to_string(),
    }
}

impl Sink {
    fn add(&self, kind: NodeKind) -> NodeId {
        let mut nodes = self.nodes.borrow_mut();
        nodes.push(new_node(kind));
        nodes.len() - 1
    }

    fn detach(&self, id: NodeId) {
        let mut nodes = self.nodes.borrow_mut();
        if let Some(p) = nodes[id].parent.take() {
            nodes[p].children.retain(|&c| c != id);
        }
    }

    /// Inserts `child` into `parent` at `index` (the end if `None`),
    /// merging text into an adjacent text node.
    fn insert(&self, parent: NodeId, index: Option<usize>, child: NodeOrText<NodeId>) {
        let child = match child {
            NodeOrText::AppendNode(id) => {
                self.detach(id);
                id
            }
            NodeOrText::AppendText(text) => {
                let mut nodes = self.nodes.borrow_mut();
                let at = index.unwrap_or(nodes[parent].children.len());
                let previous = at.checked_sub(1).map(|i| nodes[parent].children[i]);
                if let Some(prev) = previous
                    && let NodeKind::Text(t) = &mut nodes[prev].kind
                {
                    t.push_str(&text);
                    return;
                }
                let data = matches!(&nodes[parent].kind, NodeKind::Element { name, .. }
                    if name.ns == ns!(html) && DATA_TAGS.contains(&&*name.local));
                drop(nodes);
                let id = self.add(NodeKind::Text(text.to_string()));
                self.nodes.borrow_mut()[id].data = data;
                id
            }
        };
        let mut nodes = self.nodes.borrow_mut();
        nodes[child].parent = Some(parent);
        let children = &mut nodes[parent].children;
        match index {
            Some(i) => children.insert(i, child),
            None => children.push(child),
        }
    }
}

impl TreeSink for Sink {
    type Handle = NodeId;
    type Output = Self;
    type ElemName<'a> = Ref<'a, QualName>;

    fn finish(self) -> Self {
        self
    }

    fn parse_error(&self, _msg: Cow<'static, str>) {}

    fn get_document(&self) -> NodeId {
        Document::ROOT
    }

    fn elem_name<'a>(&'a self, target: &'a NodeId) -> Ref<'a, QualName> {
        Ref::map(self.nodes.borrow(), |nodes| match &nodes[*target].kind {
            NodeKind::Element { name, .. } => name,
            _ => panic!("not an element"),
        })
    }

    fn create_element(&self, name: QualName, attrs: Vec<Attribute>, flags: ElementFlags) -> NodeId {
        let attrs = attrs
            .iter()
            .map(|a| (attribute_name(&a.name), a.value.to_string()))
            .collect();
        let id = self.add(NodeKind::Element { name, attrs });
        self.nodes.borrow_mut()[id].annotation_xml_integration_point =
            flags.mathml_annotation_xml_integration_point;
        id
    }

    fn create_comment(&self, text: StrTendril) -> NodeId {
        self.add(
            processing_instruction(&text).unwrap_or_else(|| NodeKind::Comment(text.to_string())),
        )
    }

    fn create_pi(&self, _target: StrTendril, data: StrTendril) -> NodeId {
        // the HTML parser makes none
        self.add(NodeKind::Comment(data.to_string()))
    }

    fn append(&self, parent: &NodeId, child: NodeOrText<NodeId>) {
        self.insert(*parent, None, child);
    }

    fn append_based_on_parent_node(
        &self,
        element: &NodeId,
        prev_element: &NodeId,
        child: NodeOrText<NodeId>,
    ) {
        if self.nodes.borrow()[*element].parent.is_some() {
            self.append_before_sibling(element, child);
        } else {
            self.append(prev_element, child);
        }
    }

    fn append_doctype_to_document(
        &self,
        name: StrTendril,
        public_id: StrTendril,
        system_id: StrTendril,
    ) {
        let id = self.add(NodeKind::Doctype {
            name: name.to_string(),
            public_id: public_id.to_string(),
            system_id: system_id.to_string(),
        });
        self.insert(Document::ROOT, None, NodeOrText::AppendNode(id));
    }

    fn get_template_contents(&self, target: &NodeId) -> NodeId {
        // jsoup: the template's own children
        *target
    }

    fn same_node(&self, x: &NodeId, y: &NodeId) -> bool {
        x == y
    }

    fn set_quirks_mode(&self, mode: QuirksMode) {
        self.quirks.set(mode);
    }

    fn append_before_sibling(&self, sibling: &NodeId, new_node: NodeOrText<NodeId>) {
        let parent = self.nodes.borrow()[*sibling]
            .parent
            .expect("a sibling has a parent");
        if let NodeOrText::AppendNode(id) = &new_node {
            self.detach(*id);
        }
        let index = self.nodes.borrow()[parent]
            .children
            .iter()
            .position(|c| c == sibling)
            .expect("a child of its parent");
        self.insert(parent, Some(index), new_node);
    }

    fn add_attrs_if_missing(&self, target: &NodeId, attrs: Vec<Attribute>) {
        let mut nodes = self.nodes.borrow_mut();
        if let NodeKind::Element {
            attrs: existing, ..
        } = &mut nodes[*target].kind
        {
            for a in attrs {
                let name = attribute_name(&a.name);
                if !existing.iter().any(|(k, _)| *k == name) {
                    existing.push((name, a.value.to_string()));
                }
            }
        }
    }

    fn remove_from_parent(&self, target: &NodeId) {
        self.detach(*target);
    }

    fn reparent_children(&self, node: &NodeId, new_parent: &NodeId) {
        let children = std::mem::take(&mut self.nodes.borrow_mut()[*node].children);
        for c in children {
            self.nodes.borrow_mut()[c].parent = None;
            self.insert(*new_parent, None, NodeOrText::AppendNode(c));
        }
    }

    fn is_mathml_annotation_xml_integration_point(&self, handle: &NodeId) -> bool {
        self.nodes.borrow()[*handle].annotation_xml_integration_point
    }
}

/// `QualName` of an HTML element named `local` (for tests and callers that
/// build names).
pub fn html_name(local: &str) -> QualName {
    QualName::new(None, ns!(html), LocalName::from(local))
}

/// jsoup's processing instruction: a bogus comment `?name rest?` whose name
/// starts with a letter and not with `xml` (those stay comments), with
/// `rest` read as a start tag's attributes.
fn processing_instruction(data: &str) -> Option<NodeKind> {
    let body = data.strip_prefix('?')?;
    if !body.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let body = body.strip_suffix('?').unwrap_or(body);
    let tag = first_start_tag(&format!("<{body}>"))?;
    if tag.name.starts_with("xml") {
        return None;
    }
    let attrs = tag
        .attrs
        .iter()
        .map(|a| (attribute_name(&a.name), a.value.to_string()))
        .collect();
    Some(NodeKind::ProcessingInstruction {
        name: tag.name.to_string(),
        attrs,
        data: data.to_string(),
    })
}

/// The first start tag html5ever's tokenizer reads from `html`.
fn first_start_tag(html: &str) -> Option<Tag> {
    struct First(RefCell<Option<Tag>>);
    impl TokenSink for First {
        type Handle = ();
        fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
            if let Token::TagToken(t) = token
                && t.kind == TagKind::StartTag
            {
                self.0.borrow_mut().get_or_insert(t);
            }
            TokenSinkResult::Continue
        }
    }
    let tokenizer = Tokenizer::new(First(RefCell::new(None)), TokenizerOpts::default());
    let input = BufferQueue::default();
    input.push_back(StrTendril::from_slice(html));
    let _ = tokenizer.feed(&input);
    tokenizer.end();
    tokenizer.sink.0.into_inner()
}

impl Sink {
    /// A `noscript` element created from index `from` on whose parent is
    /// the `head`.
    fn head_noscript(&self, from: NodeId) -> Option<NodeId> {
        let nodes = self.nodes.borrow();
        (from..nodes.len()).find(|&id| {
            let is_named = |id: NodeId, n: &str| {
                matches!(&nodes[id].kind, NodeKind::Element { name, .. }
                    if name.ns == ns!(html) && &*name.local == n)
            };
            is_named(id, "noscript") && nodes[id].parent.is_some_and(|p| is_named(p, "head"))
        })
    }
}

/// Where the tree builder is relative to the end of the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum After {
    None,
    /// after `</body>`
    Body,
    /// after `</html>`
    Html,
}

impl JsoupTokens {
    /// Where jsoup keeps whitespace the spec drops or moves into the body:
    /// before `<html>` and after `</html>` on the document, before `<head>`
    /// and after `</body>` on `html`. `None` elsewhere.
    fn whitespace_parent(&self) -> Option<NodeId> {
        let html = self.tree_builder.sink.child_element(Document::ROOT, "html");
        match self.after.get() {
            After::Html => return Some(Document::ROOT),
            After::Body => return html,
            After::None => {}
        }
        match html {
            // the initial mode drops it, as the spec does
            None if !self.started.get() => None,
            None => Some(Document::ROOT),
            Some(h) if self.tree_builder.sink.child_element(h, "head").is_none() => Some(h),
            Some(_) => None,
        }
    }

    /// Follows `</body>` and `</html>`; other content (not a comment) goes
    /// back into the body, as the tree builder does.
    fn track_end(&self, token: &Token) {
        if is_tag(token, TagKind::EndTag, "html") {
            self.after.set(After::Html);
        } else if is_tag(token, TagKind::EndTag, "body") {
            if self.after.get() == After::None {
                self.after.set(After::Body);
            }
        } else if !matches!(
            token,
            Token::CommentToken(_) | Token::EOFToken | Token::ParseError(_)
        ) {
            self.after.set(After::None);
        }
    }
}

impl Sink {
    /// `parent`'s first child element named `name`.
    fn child_element(&self, parent: NodeId, name: &str) -> Option<NodeId> {
        let nodes = self.nodes.borrow();
        nodes[parent].children.iter().copied().find(|&c| {
            matches!(&nodes[c].kind, NodeKind::Element { name: q, .. }
                if q.ns == ns!(html) && &*q.local == name)
        })
    }
}

/// The spec's ASCII whitespace: tab, LF, FF, CR, space.
fn is_html_whitespace(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{0C}' | '\r' | ' ')
}
