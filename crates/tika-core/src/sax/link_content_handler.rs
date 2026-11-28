// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.LinkContentHandler`, `Link` and
//! `LinkBuilder`.

use std::fmt;

use crate::java::java_trim;
use crate::sax::{Attributes, ContentHandler, SaxResult, XHTML};

/// `Link`: a link found in an XHTML document. `link_type` is the element
/// name: `a`, `img`, `link`, `iframe` or `script`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    link_type: String,
    uri: String,
    title: String,
    text: String,
    rel: String,
}

impl Link {
    /// `new Link(type, uri, title, text)`: no `rel`.
    pub fn new(
        link_type: impl Into<String>,
        uri: impl Into<String>,
        title: impl Into<String>,
        text: impl Into<String>,
    ) -> Self {
        Self::with_rel(link_type, uri, title, text, "")
    }

    /// `new Link(type, uri, title, text, rel)`.
    pub fn with_rel(
        link_type: impl Into<String>,
        uri: impl Into<String>,
        title: impl Into<String>,
        text: impl Into<String>,
        rel: impl Into<String>,
    ) -> Self {
        Link {
            link_type: link_type.into(),
            uri: uri.into(),
            title: title.into(),
            text: text.into(),
            rel: rel.into(),
        }
    }

    pub fn is_anchor(&self) -> bool {
        self.link_type == "a"
    }

    pub fn is_image(&self) -> bool {
        self.link_type == "img"
    }

    pub fn is_link(&self) -> bool {
        self.link_type == "link"
    }

    pub fn is_iframe(&self) -> bool {
        self.link_type == "iframe"
    }

    pub fn is_script(&self) -> bool {
        self.link_type == "script"
    }

    /// `getType()`.
    pub fn link_type(&self) -> &str {
        &self.link_type
    }

    pub fn uri(&self) -> &str {
        &self.uri
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn rel(&self) -> &str {
        &self.rel
    }
}

/// `toString()`: the link as markup, values not escaped (as Java).
impl fmt::Display for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_image() {
            write!(f, "<img src=\"{}", self.uri)?;
            if !self.title.is_empty() {
                write!(f, "\" title=\"{}", self.title)?;
            }
            if !self.text.is_empty() {
                write!(f, "\" alt=\"{}", self.text)?;
            }
            write!(f, "\"/>")
        } else {
            write!(f, "<{} href=\"{}", self.link_type, self.uri)?;
            if !self.title.is_empty() {
                write!(f, "\" title=\"{}", self.title)?;
            }
            if !self.rel.is_empty() {
                write!(f, "\" rel=\"{}", self.rel)?;
            }
            write!(f, "\">{}</{}>", self.text, self.link_type)
        }
    }
}

/// `LinkBuilder`: a link being collected; a missing attribute is `""`.
#[derive(Debug)]
struct LinkBuilder {
    link_type: &'static str,
    text: String,
    uri: String,
    title: String,
    rel: String,
}

impl LinkBuilder {
    fn new(link_type: &'static str) -> Self {
        LinkBuilder {
            link_type,
            text: String::new(),
            uri: String::new(),
            title: String::new(),
            rel: String::new(),
        }
    }

    fn uri(mut self, uri: Option<&str>) -> Self {
        self.uri = uri.unwrap_or_default().to_string();
        self
    }

    fn title(mut self, title: Option<&str>) -> Self {
        self.title = title.unwrap_or_default().to_string();
        self
    }

    fn rel(mut self, rel: Option<&str>) -> Self {
        self.rel = rel.unwrap_or_default().to_string();
        self
    }

    /// `getLink(collapseWhitespace)`.
    fn get_link(self, collapse_whitespace: bool) -> Link {
        let text = if collapse_whitespace {
            // replaceAll("\\s+", " ").trim(): Java's \s is [ \t\n\x0B\f\r]
            let mut collapsed = String::with_capacity(self.text.len());
            let mut in_space = false;
            for c in self.text.chars() {
                if matches!(c, ' ' | '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r') {
                    if !in_space {
                        collapsed.push(' ');
                    }
                    in_space = true;
                } else {
                    collapsed.push(c);
                    in_space = false;
                }
            }
            java_trim(&collapsed).to_string()
        } else {
            self.text
        };
        Link::with_rel(self.link_type, self.uri, self.title, text, self.rel)
    }
}

/// `LinkContentHandler`: collects the links (`a`, `img`, `link`, `iframe`,
/// and `script` with a `src`) of an XHTML document. The text inside a link
/// is its text, also for every link it is nested in; an image's `alt` is
/// its text.
#[derive(Debug, Default)]
pub struct LinkContentHandler {
    /// innermost link last (Java: first in a `LinkedList`)
    builders: Vec<LinkBuilder>,
    links: Vec<Link>,
    collapse_whitespace_in_anchor: bool,
}

impl LinkContentHandler {
    pub fn new() -> Self {
        Self::default()
    }

    /// `new LinkContentHandler(collapseWhitespaceInAnchor)`: runs of
    /// whitespace in link text become one space, and the text is trimmed.
    pub fn with_collapse_whitespace(collapse_whitespace_in_anchor: bool) -> Self {
        LinkContentHandler {
            collapse_whitespace_in_anchor,
            ..Self::default()
        }
    }

    /// `getLinks()`.
    pub fn links(&self) -> &[Link] {
        &self.links
    }

    /// The collected links, taken.
    pub fn into_links(self) -> Vec<Link> {
        self.links
    }

    fn append(&mut self, ch: &str) {
        for builder in &mut self.builders {
            builder.text.push_str(ch);
        }
    }
}

/// Not a decorator (Java extends `DefaultHandler`): every other event is
/// ignored.
impl ContentHandler for LinkContentHandler {
    fn start_element(
        &mut self,
        uri: &str,
        local_name: &str,
        _q_name: &str,
        atts: &Attributes,
    ) -> SaxResult {
        if uri != XHTML {
            return Ok(());
        }
        let get = |name| atts.get_value_ns("", name);
        let builder = match local_name {
            "a" => LinkBuilder::new("a")
                .uri(get("href"))
                .title(get("title"))
                .rel(get("rel")),
            "link" => LinkBuilder::new("link").uri(get("href")).rel(get("rel")),
            "script" => match get("src") {
                Some(src) => LinkBuilder::new("script").uri(Some(src)),
                None => return Ok(()),
            },
            "iframe" => LinkBuilder::new("iframe").uri(get("src")),
            "img" => LinkBuilder::new("img")
                .uri(get("src"))
                .title(get("title"))
                .rel(get("rel")),
            _ => return Ok(()),
        };
        self.builders.push(builder);
        if local_name == "img"
            && let Some(alt) = get("alt")
        {
            self.append(alt);
        }
        Ok(())
    }

    fn characters(&mut self, ch: &str) -> SaxResult {
        self.append(ch);
        Ok(())
    }

    fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
        self.append(ch);
        Ok(())
    }

    fn end_element(&mut self, uri: &str, local_name: &str, _q_name: &str) -> SaxResult {
        if uri == XHTML
            && matches!(local_name, "a" | "img" | "link" | "script" | "iframe")
            // not every </script> closes a link: an embedded script has none
            && self.builders.last().is_some_and(|b| b.link_type == local_name)
        {
            let builder = self.builders.pop().expect("checked above");
            self.links
                .push(builder.get_link(self.collapse_whitespace_in_anchor));
        }
        Ok(())
    }
}
