// SPDX-License-Identifier: Apache-2.0

//! jsoup's `Node`/`Element` navigation and mutation over the arena.
//!
//! A node taken out of the tree (`remove`, `empty`, `replace_with`) stays
//! in the arena, detached, as a jsoup node without a parent does: it can be
//! put back anywhere. Clones are new detached nodes in the same arena.

use html5ever::{LocalName, QualName, ns};

use crate::{Document, Node, NodeId, NodeKind};

impl Document {
    /// `new Document(baseUri)`: an empty document (no `html` element).
    pub fn new(location: &str) -> Self {
        Document {
            nodes: vec![Node {
                kind: NodeKind::Document,
                parent: None,
                children: Vec::new(),
                data: false,
                annotation_xml_integration_point: false,
            }],
            location: location.to_string(),
            self_closed: Vec::new(),
        }
    }

    /// The base URI the document was parsed with (`Document.location()`).
    pub fn location(&self) -> &str {
        &self.location
    }

    /// `node.parentNode()` (for a child of the root: [`Document::ROOT`]).
    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.nodes[id].parent
    }

    /// `node.childNodes()`.
    pub fn children(&self, id: NodeId) -> &[NodeId] {
        &self.nodes[id].children
    }

    /// Whether `id` is an element (not the document).
    pub fn is_element(&self, id: NodeId) -> bool {
        matches!(self.nodes[id].kind, NodeKind::Element { .. })
    }

    /// An element's attributes, in order (empty for other nodes).
    pub fn element_attrs(&self, id: NodeId) -> &[(String, String)] {
        match &self.nodes[id].kind {
            NodeKind::Element { attrs, .. } => attrs,
            _ => &[],
        }
    }

    /// The text of a text or data node.
    pub fn text(&self, id: NodeId) -> Option<&str> {
        match &self.nodes[id].kind {
            NodeKind::Text(t) => Some(t),
            _ => None,
        }
    }

    /// `element.children()`: the child elements.
    pub fn element_children(&self, id: NodeId) -> Vec<NodeId> {
        self.nodes[id]
            .children
            .iter()
            .copied()
            .filter(|&c| self.is_element(c))
            .collect()
    }

    /// `element.childrenSize()`.
    pub fn element_children_count(&self, id: NodeId) -> usize {
        self.nodes[id]
            .children
            .iter()
            .filter(|&&c| self.is_element(c))
            .count()
    }

    /// `element.child(index)`: the `index`th child element.
    pub fn element_child(&self, id: NodeId, index: usize) -> Option<NodeId> {
        self.nodes[id]
            .children
            .iter()
            .copied()
            .filter(|&c| self.is_element(c))
            .nth(index)
    }

    /// `element.firstElementChild()`.
    pub fn first_element_child(&self, id: NodeId) -> Option<NodeId> {
        self.element_child(id, 0)
    }

    /// `node.firstChild()`.
    pub fn first_child(&self, id: NodeId) -> Option<NodeId> {
        self.nodes[id].children.first().copied()
    }

    /// `node.lastChild()`.
    pub fn last_child(&self, id: NodeId) -> Option<NodeId> {
        self.nodes[id].children.last().copied()
    }

    /// `node.siblingIndex()`: the index among the parent's child nodes.
    pub fn sibling_index(&self, id: NodeId) -> Option<usize> {
        let parent = self.nodes[id].parent?;
        self.nodes[parent].children.iter().position(|&c| c == id)
    }

    /// `node.nextSibling()`.
    pub fn next_sibling(&self, id: NodeId) -> Option<NodeId> {
        let parent = self.nodes[id].parent?;
        let i = self.sibling_index(id)?;
        self.nodes[parent].children.get(i + 1).copied()
    }

    /// `node.previousSibling()`.
    pub fn previous_sibling(&self, id: NodeId) -> Option<NodeId> {
        let parent = self.nodes[id].parent?;
        let i = self.sibling_index(id)?;
        i.checked_sub(1).map(|i| self.nodes[parent].children[i])
    }

    /// `element.nextElementSibling()`.
    pub fn next_element_sibling(&self, id: NodeId) -> Option<NodeId> {
        let parent = self.nodes[id].parent?;
        let i = self.sibling_index(id)?;
        self.nodes[parent].children[i + 1..]
            .iter()
            .copied()
            .find(|&c| self.is_element(c))
    }

    /// `element.previousElementSibling()`.
    pub fn previous_element_sibling(&self, id: NodeId) -> Option<NodeId> {
        let parent = self.nodes[id].parent?;
        let i = self.sibling_index(id)?;
        self.nodes[parent].children[..i]
            .iter()
            .rev()
            .copied()
            .find(|&c| self.is_element(c))
    }

    /// `element.getAllElements()` without the document itself: `id` (when
    /// an element) and the elements under it, in document order.
    pub fn elements_under(&self, id: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            if self.is_element(n) {
                out.push(n);
            }
            stack.extend(self.nodes[n].children.iter().rev());
        }
        out
    }

    /// `document.body()`: the first `body` or `frameset` child of `html`.
    pub fn body(&self) -> Option<NodeId> {
        let html = self.nodes[Self::ROOT]
            .children
            .iter()
            .copied()
            .find(|&c| self.element_name(c) == Some("html"))?;
        self.nodes[html]
            .children
            .iter()
            .copied()
            .find(|&c| matches!(self.element_name(c), Some("body" | "frameset")))
    }

    /// `document.createElement(name)`: a detached HTML element.
    pub fn create_element(&mut self, name: &str) -> NodeId {
        self.push(NodeKind::Element {
            name: QualName::new(None, ns!(html), LocalName::from(name)),
            attrs: Vec::new(),
        })
    }

    /// `new TextNode(text)`: a detached text node.
    pub fn create_text(&mut self, text: &str) -> NodeId {
        self.push(NodeKind::Text(text.to_string()))
    }

    fn push(&mut self, kind: NodeKind) -> NodeId {
        self.nodes.push(Node {
            kind,
            parent: None,
            children: Vec::new(),
            data: false,
            annotation_xml_integration_point: false,
        });
        self.nodes.len() - 1
    }

    /// `node.remove()`: takes `id` out of its parent.
    pub fn remove(&mut self, id: NodeId) {
        if let Some(p) = self.nodes[id].parent.take() {
            self.nodes[p].children.retain(|&c| c != id);
        }
    }

    /// `element.appendChild(child)`: moves `child` to the end of `parent`.
    pub fn append_child(&mut self, parent: NodeId, child: NodeId) {
        self.remove(child);
        self.nodes[child].parent = Some(parent);
        self.nodes[parent].children.push(child);
    }

    /// `node.replaceWith(other)`: puts `other` (taken from where it was) in
    /// `id`'s place; `id` is left detached.
    pub fn replace_with(&mut self, id: NodeId, other: NodeId) {
        if id == other {
            return;
        }
        self.remove(other);
        let Some(parent) = self.nodes[id].parent.take() else {
            return;
        };
        let children = &mut self.nodes[parent].children;
        if let Some(i) = children.iter().position(|&c| c == id) {
            children[i] = other;
        }
        self.nodes[other].parent = Some(parent);
    }

    /// `element.empty()`: detaches every child.
    pub fn empty(&mut self, id: NodeId) {
        for c in std::mem::take(&mut self.nodes[id].children) {
            self.nodes[c].parent = None;
        }
    }

    /// `element.attr(key, value)` (`putIgnoreCase`: an existing attribute
    /// of that name in any case takes the value and `key`'s spelling).
    pub fn set_attr(&mut self, id: NodeId, key: &str, value: &str) {
        if let NodeKind::Element { attrs, .. } = &mut self.nodes[id].kind {
            match attrs.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
                Some(a) => *a = (key.to_string(), value.to_string()),
                None => attrs.push((key.to_string(), value.to_string())),
            }
        }
    }

    /// `element.removeAttr(key)` (ignoring case).
    pub fn remove_attr(&mut self, id: NodeId, key: &str) {
        if let NodeKind::Element { attrs, .. } = &mut self.nodes[id].kind {
            attrs.retain(|(k, _)| !k.eq_ignore_ascii_case(key));
        }
    }

    /// `element.tagName(name)`: renames in place, keeping the namespace.
    pub fn rename(&mut self, id: NodeId, local: &str) {
        if let NodeKind::Element { name, .. } = &mut self.nodes[id].kind {
            name.local = LocalName::from(local);
        }
    }

    /// `node.clone()`: a detached deep copy.
    pub fn deep_clone(&mut self, id: NodeId) -> NodeId {
        let copy = self.copy_node(id);
        let mut stack = vec![(id, copy)];
        while let Some((from, to)) = stack.pop() {
            for i in 0..self.nodes[from].children.len() {
                let c = self.nodes[from].children[i];
                let cc = self.copy_node(c);
                self.nodes[cc].parent = Some(to);
                self.nodes[to].children.push(cc);
                stack.push((c, cc));
            }
        }
        copy
    }

    fn copy_node(&mut self, id: NodeId) -> NodeId {
        let node = &self.nodes[id];
        let copy = Node {
            kind: node.kind.clone(),
            parent: None,
            children: Vec::new(),
            data: node.data,
            annotation_xml_integration_point: node.annotation_xml_integration_point,
        };
        self.nodes.push(copy);
        self.nodes.len() - 1
    }

    /// A detached deep copy of `from`'s node `id` in this document (jsoup
    /// moves nodes between documents; an arena copies them).
    pub fn import(&mut self, from: &Document, id: NodeId) -> NodeId {
        let copy = self.push(from.nodes[id].kind.clone());
        self.nodes[copy].data = from.nodes[id].data;
        for q in &from.self_closed {
            if !self.self_closed.contains(q) {
                self.self_closed.push(q.clone());
            }
        }
        let mut stack = vec![(id, copy)];
        while let Some((src, dst)) = stack.pop() {
            for &c in &from.nodes[src].children {
                let cc = self.push(from.nodes[c].kind.clone());
                self.nodes[cc].data = from.nodes[c].data;
                self.nodes[cc].parent = Some(dst);
                self.nodes[dst].children.push(cc);
                stack.push((c, cc));
            }
        }
        copy
    }
}
