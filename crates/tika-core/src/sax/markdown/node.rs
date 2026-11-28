// SPDX-License-Identifier: Apache-2.0

//! The commonmark-java node tree (`org.commonmark.node.*` and the GFM
//! table/strikethrough nodes) the Markdown handler builds: an arena of
//! nodes linked as commonmark's are (parent, first/last child,
//! previous/next sibling), addressed by [`NodeId`] so identity is id
//! equality.

/// A node in a [`Tree`].
pub(crate) type NodeId = usize;

/// The node classes used, with their fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Kind {
    Document,
    Paragraph,
    Heading(u8),
    BlockQuote,
    /// `BulletList` (marker `-`, tight).
    BulletList,
    /// `OrderedList` (start 1, delimiter `.`, tight).
    OrderedList,
    ListItem,
    /// `FencedCodeBlock` with a `` ` `` fence and no fence length.
    FencedCodeBlock(String),
    ThematicBreak(String),
    HtmlBlock(String),
    Text(String),
    Code(String),
    Emphasis,
    StrongEmphasis,
    /// GFM `Strikethrough("~~")`.
    Strikethrough,
    Link(String),
    Image(String),
    HardLineBreak,
    /// Never built by the handler; only in parsed test documents.
    #[cfg_attr(not(test), expect(dead_code))]
    SoftLineBreak,
    HtmlInline(String),
    TableBlock,
    TableHead,
    TableBody,
    TableRow,
    /// `TableCell` (`header` flag; alignment always unset).
    TableCell(bool),
}

impl Kind {
    /// `instanceof ListBlock`.
    pub(crate) fn is_list_block(&self) -> bool {
        matches!(self, Kind::BulletList | Kind::OrderedList)
    }
}

#[derive(Debug)]
struct Data {
    kind: Kind,
    parent: Option<NodeId>,
    first_child: Option<NodeId>,
    last_child: Option<NodeId>,
    prev: Option<NodeId>,
    next: Option<NodeId>,
}

/// The arena; node 0 is the `Document`. Unlinked nodes stay allocated.
#[derive(Debug)]
pub(crate) struct Tree {
    nodes: Vec<Data>,
}

impl Tree {
    pub(crate) const DOCUMENT: NodeId = 0;

    pub(crate) fn new() -> Self {
        let mut tree = Tree { nodes: Vec::new() };
        tree.create(Kind::Document);
        tree
    }

    /// A new, unlinked node.
    pub(crate) fn create(&mut self, kind: Kind) -> NodeId {
        self.nodes.push(Data {
            kind,
            parent: None,
            first_child: None,
            last_child: None,
            prev: None,
            next: None,
        });
        self.nodes.len() - 1
    }

    pub(crate) fn kind(&self, n: NodeId) -> &Kind {
        &self.nodes[n].kind
    }

    pub(crate) fn kind_mut(&mut self, n: NodeId) -> &mut Kind {
        &mut self.nodes[n].kind
    }

    pub(crate) fn parent(&self, n: NodeId) -> Option<NodeId> {
        self.nodes[n].parent
    }

    pub(crate) fn first_child(&self, n: NodeId) -> Option<NodeId> {
        self.nodes[n].first_child
    }

    pub(crate) fn last_child(&self, n: NodeId) -> Option<NodeId> {
        self.nodes[n].last_child
    }

    pub(crate) fn prev(&self, n: NodeId) -> Option<NodeId> {
        self.nodes[n].prev
    }

    pub(crate) fn next(&self, n: NodeId) -> Option<NodeId> {
        self.nodes[n].next
    }

    /// The children of `n`, in order.
    pub(crate) fn children(&self, n: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut c = self.first_child(n);
        while let Some(id) = c {
            out.push(id);
            c = self.next(id);
        }
        out
    }

    /// `parent.appendChild(child)`.
    pub(crate) fn append_child(&mut self, parent: NodeId, child: NodeId) {
        self.unlink(child);
        self.nodes[child].parent = Some(parent);
        match self.nodes[parent].last_child {
            Some(last) => {
                self.nodes[last].next = Some(child);
                self.nodes[child].prev = Some(last);
            }
            None => self.nodes[parent].first_child = Some(child),
        }
        self.nodes[parent].last_child = Some(child);
    }

    /// `node.insertBefore(sibling)`: `sibling` goes right before `node`.
    pub(crate) fn insert_before(&mut self, node: NodeId, sibling: NodeId) {
        self.unlink(sibling);
        let prev = self.nodes[node].prev;
        let parent = self.nodes[node].parent;
        self.nodes[sibling].prev = prev;
        if let Some(p) = prev {
            self.nodes[p].next = Some(sibling);
        }
        self.nodes[sibling].next = Some(node);
        self.nodes[node].prev = Some(sibling);
        self.nodes[sibling].parent = parent;
        if let Some(parent) = parent
            && self.nodes[parent].first_child == Some(node)
        {
            self.nodes[parent].first_child = Some(sibling);
        }
    }

    /// `node.insertAfter(sibling)`: `sibling` goes right after `node`.
    pub(crate) fn insert_after(&mut self, node: NodeId, sibling: NodeId) {
        self.unlink(sibling);
        let next = self.nodes[node].next;
        let parent = self.nodes[node].parent;
        self.nodes[sibling].next = next;
        if let Some(n) = next {
            self.nodes[n].prev = Some(sibling);
        }
        self.nodes[sibling].prev = Some(node);
        self.nodes[node].next = Some(sibling);
        self.nodes[sibling].parent = parent;
        if let Some(parent) = parent
            && self.nodes[parent].last_child == Some(node)
        {
            self.nodes[parent].last_child = Some(sibling);
        }
    }

    /// `node.unlink()`.
    pub(crate) fn unlink(&mut self, n: NodeId) {
        let (prev, next, parent) = (self.nodes[n].prev, self.nodes[n].next, self.nodes[n].parent);
        match prev {
            Some(p) => self.nodes[p].next = next,
            None => {
                if let Some(parent) = parent {
                    self.nodes[parent].first_child = next;
                }
            }
        }
        match next {
            Some(x) => self.nodes[x].prev = prev,
            None => {
                if let Some(parent) = parent {
                    self.nodes[parent].last_child = prev;
                }
            }
        }
        self.nodes[n].parent = None;
        self.nodes[n].prev = None;
        self.nodes[n].next = None;
    }
}
