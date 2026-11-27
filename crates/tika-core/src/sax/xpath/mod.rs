// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.xpath`: a tiny XPath subset compiled to
//! [`Matcher`]s that [`MatchingContentHandler`] uses to filter SAX events.
//!
//! Java's `Matcher` class hierarchy is one enum; matchers are shared as
//! `Arc<Matcher>` and compared by identity (`Arc::ptr_eq`) where Java uses
//! `==`. A `null` namespace is `None`.

mod matching_content_handler;

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

pub use matching_content_handler::MatchingContentHandler;

/// An XPath step state: what matches here and where a child element leads.
#[derive(Debug, PartialEq, Eq)]
pub enum Matcher {
    /// `Matcher.FAIL` (the base class): matches nothing.
    Fail,
    /// `ElementMatcher`: the current element.
    Element,
    /// `TextMatcher`: text in the current element.
    Text,
    /// `NodeMatcher`: element, attributes and text.
    Node,
    /// `AttributeMatcher`: any attribute.
    Attribute,
    /// `ChildMatcher`: any child element continues with `then`.
    Child(Arc<Matcher>),
    /// `NamedElementMatcher`: a child with this name continues with `then`.
    NamedElement {
        namespace: Option<String>,
        name: String,
        then: Arc<Matcher>,
    },
    /// `NamedAttributeMatcher`: the attribute with this name.
    NamedAttribute {
        namespace: Option<String>,
        name: String,
    },
    /// `SubtreeMatcher`: `then`, at any depth.
    Subtree(Arc<Matcher>),
    /// `CompositeMatcher`: either of two.
    Composite(Arc<Matcher>, Arc<Matcher>),
}

/// `Matcher.FAIL`.
pub static FAIL: LazyLock<Arc<Matcher>> = LazyLock::new(|| Arc::new(Matcher::Fail));
/// `ElementMatcher.INSTANCE`.
pub static ELEMENT: LazyLock<Arc<Matcher>> = LazyLock::new(|| Arc::new(Matcher::Element));
/// `TextMatcher.INSTANCE`.
pub static TEXT: LazyLock<Arc<Matcher>> = LazyLock::new(|| Arc::new(Matcher::Text));
/// `NodeMatcher.INSTANCE`.
pub static NODE: LazyLock<Arc<Matcher>> = LazyLock::new(|| Arc::new(Matcher::Node));
/// `AttributeMatcher.INSTANCE`.
pub static ATTRIBUTE: LazyLock<Arc<Matcher>> = LazyLock::new(|| Arc::new(Matcher::Attribute));

impl Matcher {
    /// `Matcher.FAIL`, shared.
    pub fn fail() -> Arc<Matcher> {
        Arc::clone(&FAIL)
    }

    /// The state for a child element `namespace:name`.
    pub fn descend<'n>(
        self: &Arc<Self>,
        namespace: impl Into<Option<&'n str>>,
        name: &str,
    ) -> Arc<Matcher> {
        let namespace = namespace.into();
        match &**self {
            Matcher::Child(then) => Arc::clone(then),
            Matcher::NamedElement {
                namespace: ns,
                name: n,
                then,
            } => {
                if ns.as_deref() == namespace && n == name {
                    Arc::clone(then)
                } else {
                    Matcher::fail()
                }
            }
            Matcher::Subtree(then) => {
                let next = then.descend(namespace, name);
                if *next == Matcher::Fail || Arc::ptr_eq(&next, then) {
                    Arc::clone(self)
                } else {
                    Arc::new(Matcher::Composite(next, Arc::clone(self)))
                }
            }
            Matcher::Composite(a0, b0) => {
                let a = a0.descend(namespace, name);
                let b = b0.descend(namespace, name);
                if *a == Matcher::Fail {
                    b
                } else if *b == Matcher::Fail {
                    a
                } else if Arc::ptr_eq(a0, &a) && Arc::ptr_eq(b0, &b) {
                    Arc::clone(self)
                } else {
                    Arc::new(Matcher::Composite(a, b))
                }
            }
            _ => Matcher::fail(),
        }
    }

    pub fn matches_element(&self) -> bool {
        match self {
            Matcher::Element | Matcher::Node => true,
            Matcher::Subtree(then) => then.matches_element(),
            Matcher::Composite(a, b) => a.matches_element() || b.matches_element(),
            _ => false,
        }
    }

    pub fn matches_attribute<'n>(&self, namespace: impl Into<Option<&'n str>>, name: &str) -> bool {
        let namespace = namespace.into();
        match self {
            Matcher::Node | Matcher::Attribute => true,
            Matcher::NamedAttribute {
                namespace: ns,
                name: n,
            } => ns.as_deref() == namespace && n == name,
            Matcher::Subtree(then) => then.matches_attribute(namespace, name),
            Matcher::Composite(a, b) => {
                a.matches_attribute(namespace, name) || b.matches_attribute(namespace, name)
            }
            _ => false,
        }
    }

    pub fn matches_text(&self) -> bool {
        match self {
            Matcher::Text | Matcher::Node => true,
            Matcher::Subtree(then) => then.matches_text(),
            Matcher::Composite(a, b) => a.matches_text() || b.matches_text(),
            _ => false,
        }
    }
}

/// `XPathParser`: compiles the subset Tika uses (`/a/b`, `/prefix:a`,
/// `/*`, `//a`, `/@name`, `/@*`, `/text()`, `/node()`,
/// `/descendant::node()`). Anything else is [`FAIL`].
#[derive(Debug, Clone, Default)]
pub struct XPathParser {
    prefixes: HashMap<Option<String>, Option<String>>,
}

/// Split `prefix:name` (no colon: no prefix).
fn split_prefix(name: &str) -> (Option<String>, &str) {
    match name.find(':') {
        Some(colon) => (Some(name[..colon].to_string()), &name[colon + 1..]),
        None => (None, name),
    }
}

impl XPathParser {
    pub fn new() -> Self {
        XPathParser::default()
    }

    /// `new XPathParser(prefix, namespace)`.
    pub fn with_prefix<'p, 'n>(
        prefix: impl Into<Option<&'p str>>,
        namespace: impl Into<Option<&'n str>>,
    ) -> Self {
        let mut p = XPathParser::new();
        p.add_prefix(prefix, namespace);
        p
    }

    /// `addPrefix(prefix, namespace)`: `None` prefix is unprefixed names.
    /// Without it, unprefixed names match nothing.
    pub fn add_prefix<'p, 'n>(
        &mut self,
        prefix: impl Into<Option<&'p str>>,
        namespace: impl Into<Option<&'n str>>,
    ) {
        self.prefixes.insert(
            prefix.into().map(str::to_string),
            namespace.into().map(str::to_string),
        );
    }

    pub fn parse(&self, xpath: &str) -> Arc<Matcher> {
        match xpath {
            "/text()" => return Arc::clone(&TEXT),
            "/node()" => return Arc::clone(&NODE),
            // the single colon is accepted for compatibility
            "/descendant::node()" | "/descendant:node()" => {
                return Arc::new(Matcher::Composite(
                    Arc::clone(&TEXT),
                    Arc::new(Matcher::Child(Arc::new(Matcher::Subtree(Arc::clone(
                        &NODE,
                    ))))),
                ));
            }
            "/@*" => return Arc::clone(&ATTRIBUTE),
            "" => return Arc::clone(&ELEMENT),
            _ => {}
        }
        if let Some(name) = xpath.strip_prefix("/@") {
            let (prefix, name) = split_prefix(name);
            match self.prefixes.get(&prefix) {
                Some(ns) => Arc::new(Matcher::NamedAttribute {
                    namespace: ns.clone(),
                    name: name.to_string(),
                }),
                None => Matcher::fail(),
            }
        } else if let Some(rest) = xpath.strip_prefix("/*") {
            Arc::new(Matcher::Child(self.parse(rest)))
        } else if xpath.starts_with("///") {
            Matcher::fail()
        } else if xpath.starts_with("//") {
            Arc::new(Matcher::Subtree(self.parse(&xpath[1..])))
        } else if let Some(path) = xpath.strip_prefix('/') {
            let slash = path.find('/').unwrap_or(path.len());
            let (prefix, name) = split_prefix(&path[..slash]);
            match self.prefixes.get(&prefix) {
                Some(ns) => Arc::new(Matcher::NamedElement {
                    namespace: ns.clone(),
                    name: name.to_string(),
                    then: self.parse(&path[slash..]),
                }),
                None => Matcher::fail(),
            }
        } else {
            Matcher::fail()
        }
    }
}
