// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.XHTMLContentHandler` and
//! `SAXOutputConfig`.

use std::borrow::Cow;
use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use crate::metadata::{Metadata, http_headers, tika_core_properties};
use crate::parser::ParseContext;
use crate::sax::safe_content_handler::is_invalid_xml;
use crate::sax::{Attributes, ContentHandler, SafeContentHandler, SaxResult};

/// `XHTMLContentHandler.XHTML`: the XHTML namespace.
pub const XHTML: &str = "http://www.w3.org/1999/xhtml";

/// `XHTMLContentHandler.ENDLINE`: elements followed by a newline.
pub const ENDLINE: [&str; 29] = [
    "p",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "div",
    "ul",
    "ol",
    "dl",
    "pre",
    "hr",
    "blockquote",
    "address",
    "fieldset",
    "table",
    "form",
    "noscript",
    "li",
    "dt",
    "dd",
    "noframes",
    "br",
    "tr",
    "select",
    "option",
    "link",
    "script",
];

/// Elements that start the `<head>` without ending it.
const HEAD: [&str; 5] = ["title", "link", "base", "meta", "script"];
/// Elements this handler writes itself (callers' are dropped).
const AUTO: [&str; 2] = ["head", "frameset"];
/// Elements indented with a tab.
const INDENT: [&str; 6] = ["li", "dd", "dt", "td", "th", "frame"];
/// Inline formatting that is dropped when empty or blank, with its edge
/// whitespace moved outside.
const TRIMMED_INLINE: [&str; 6] = ["b", "strong", "i", "em", "sup", "sub"];

/// `SAXOutputConfig`: what `XHTMLContentHandler` (and parsers) write
/// besides the content; looked up in the `ParseContext`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaxOutputConfig {
    write_metadata_to_head: bool,
    include_title: bool,
    write_file_name_to_content: bool,
}

impl Default for SaxOutputConfig {
    fn default() -> Self {
        SaxOutputConfig {
            write_metadata_to_head: true,
            include_title: true,
            write_file_name_to_content: true,
        }
    }
}

impl SaxOutputConfig {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn is_write_metadata_to_head(&self) -> bool {
        self.write_metadata_to_head
    }
    pub fn set_write_metadata_to_head(&mut self, v: bool) {
        self.write_metadata_to_head = v;
    }
    pub fn is_include_title(&self) -> bool {
        self.include_title
    }
    pub fn set_include_title(&mut self, v: bool) {
        self.include_title = v;
    }
    pub fn is_write_file_name_to_content(&self) -> bool {
        self.write_file_name_to_content
    }
    pub fn set_write_file_name_to_content(&mut self, v: bool) {
        self.write_file_name_to_content = v;
    }
}

/// `XHTMLContentHandler.isInvalid`: XML-invalid, or a C1 control
/// (U+007F..U+009F).
fn is_invalid_xhtml(ch: u32) -> bool {
    is_invalid_xml(ch) || (0x7F..=0x9F).contains(&ch)
}

/// `Character.isWhitespace(c) || Character.isSpaceChar(c)`.
fn is_whitespace(c: char) -> bool {
    crate::java::java_is_whitespace(c) || matches!(c, '\u{A0}' | '\u{2007}' | '\u{202F}')
}

/// Turns a parser's body events into a complete XHTML document: writes
/// `<html>`, `<head>` (metadata as `<meta>`, the title) and `<body>`
/// itself, adds newlines after block elements and tabs before list and
/// table items, drops empty or blank inline formatting (`b`, `i`, ...)
/// and moves its edge whitespace outside, and replaces characters invalid
/// in XHTML (via [`SafeContentHandler`]).
pub struct XhtmlContentHandler<'a, 'm> {
    safe: SafeContentHandler<'a>,
    metadata: HeadMetadata<'m>,
    write_metadata_to_head: bool,
    include_title: bool,
    document_started: bool,
    head_started: bool,
    head_ended: bool,
    use_frameset: bool,
    /// Held inline starts: `(uri, local, qName, attributes)`.
    pending_starts: Vec<(String, String, String, Attributes)>,
    held_whitespace: String,
    open_trimmed: i32,
}

impl fmt::Debug for XhtmlContentHandler<'_, '_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("XhtmlContentHandler")
            .field("head_started", &self.head_started)
            .field("head_ended", &self.head_ended)
            .field("pending_starts", &self.pending_starts.len())
            .field("open_trimmed", &self.open_trimmed)
            .finish_non_exhaustive()
    }
}

fn empty() -> Attributes {
    Attributes::new()
}

impl<'a, 'm> XhtmlContentHandler<'a, 'm> {
    /// `new XHTMLContentHandler(handler, metadata)`. The metadata is read
    /// when the head is written (at the first body event).
    pub fn new(handler: impl ContentHandler + 'a, metadata: &'m Metadata) -> Self {
        Self::with_context(handler, metadata, None)
    }

    /// As [`with_context`](Self::with_context), over metadata the caller
    /// keeps writing while the handler lives (Java shares the live
    /// `Metadata`): the head shows it as it is when the head is written.
    pub fn with_shared_metadata(
        handler: impl ContentHandler + 'a,
        metadata: Rc<RefCell<Metadata>>,
        parse_context: Option<&ParseContext>,
    ) -> Self {
        let mut xhtml = Self::with_context(handler, &EMPTY, parse_context);
        xhtml.metadata = HeadMetadata::Shared(metadata);
        xhtml
    }

    /// `new XHTMLContentHandler(handler, metadata, parseContext)`: honours
    /// the context's [`SaxOutputConfig`].
    pub fn with_context(
        handler: impl ContentHandler + 'a,
        metadata: &'m Metadata,
        parse_context: Option<&ParseContext>,
    ) -> Self {
        let config = parse_context
            .and_then(ParseContext::get::<SaxOutputConfig>)
            .copied()
            .unwrap_or_default();
        XhtmlContentHandler {
            safe: SafeContentHandler::with_validity(handler, is_invalid_xhtml),
            metadata: HeadMetadata::Borrowed(metadata),
            write_metadata_to_head: config.write_metadata_to_head,
            include_title: config.include_title,
            document_started: false,
            head_started: false,
            head_ended: false,
            use_frameset: false,
            pending_starts: Vec::new(),
            held_whitespace: String::new(),
            open_trimmed: 0,
        }
    }

    fn lazy_start_head(&mut self) -> SaxResult {
        if !self.head_started {
            self.head_started = true;
            // straight to the next handler: our start_element drops these
            let mut html_attrs = Attributes::new();
            if let Some(lang) = self.metadata.get().get(&*http_headers::CONTENT_LANGUAGE) {
                html_attrs.add_attribute("", "lang", "lang", "CDATA", lang);
            }
            self.safe
                .start_element(XHTML, "html", "html", &html_attrs)?;
            self.newline()?;
            self.safe.start_element(XHTML, "head", "head", &empty())?;
            self.newline()?;
        }
        Ok(())
    }

    fn lazy_end_head(&mut self, is_frameset: bool) -> SaxResult {
        self.lazy_start_head()?;
        if self.head_ended {
            return Ok(());
        }
        self.head_ended = true;
        self.use_frameset = is_frameset;
        // TIKA-478: every metadata value except "title" (dc:title included)
        if self.write_metadata_to_head {
            let metadata = self.metadata.get();
            for name in metadata.java_names() {
                if name == "title" {
                    continue;
                }
                for value in metadata.get_values(name) {
                    let mut attributes = Attributes::new();
                    attributes.add_attribute("", "name", "name", "CDATA", name);
                    attributes.add_attribute("", "content", "content", "CDATA", value);
                    self.safe
                        .start_element(XHTML, "meta", "meta", &attributes)?;
                    self.safe.end_element(XHTML, "meta", "meta")?;
                    self.newline()?;
                }
            }
        }
        if self.include_title {
            self.safe.start_element(XHTML, "title", "title", &empty())?;
            // TIKA-725: an empty characters event, for <title></title>
            let metadata = self.metadata.get();
            let title = metadata.get(&*tika_core_properties::TITLE).unwrap_or("");
            self.safe.characters(title)?;
            self.safe.end_element(XHTML, "title", "title")?;
            self.newline()?;
        }
        self.safe.end_element(XHTML, "head", "head")?;
        self.newline()?;
        if self.use_frameset {
            self.safe
                .start_element(XHTML, "frameset", "frameset", &empty())
        } else {
            self.safe.start_element(XHTML, "body", "body", &empty())
        }
    }

    fn flush_held(&mut self) -> SaxResult {
        if !self.held_whitespace.is_empty() {
            let ws = std::mem::take(&mut self.held_whitespace);
            self.safe.characters(&ws)?;
        }
        let pending = std::mem::take(&mut self.pending_starts);
        for (uri, local, name, atts) in &pending {
            self.safe.start_element(uri, local, name, atts)?;
            self.open_trimmed += 1;
        }
        Ok(())
    }

    // ---- public convenience methods ----

    /// `startElement(name)`: an XHTML element without attributes.
    pub fn start_element_named(&mut self, name: &str) -> SaxResult {
        self.start_element(XHTML, name, name, &empty())
    }

    /// `startElement(name, attribute, value)`.
    pub fn start_element_with(&mut self, name: &str, attribute: &str, value: &str) -> SaxResult {
        let mut attributes = Attributes::new();
        attributes.add_attribute("", attribute, attribute, "CDATA", value);
        self.start_element(XHTML, name, name, &attributes)
    }

    /// `startElement(name, attributes)`.
    pub fn start_element_attrs(&mut self, name: &str, attributes: &Attributes) -> SaxResult {
        self.start_element(XHTML, name, name, attributes)
    }

    /// `endElement(name)`.
    pub fn end_element_named(&mut self, name: &str) -> SaxResult {
        self.end_element(XHTML, name, name)
    }

    /// `characters(String)`: nothing for `None` or `""`.
    pub fn characters_str<'s>(&mut self, characters: impl Into<Option<&'s str>>) -> SaxResult {
        match characters.into() {
            Some(s) if !s.is_empty() => self.characters(s),
            _ => Ok(()),
        }
    }

    /// `newline()`: a `\n` as ignorable whitespace.
    pub fn newline(&mut self) -> SaxResult {
        self.ignorable_whitespace("\n")
    }

    /// `element(name, value)`: `<name>value</name>`, nothing for `None` or
    /// `""`.
    pub fn element<'s>(&mut self, name: &str, value: impl Into<Option<&'s str>>) -> SaxResult {
        match value.into() {
            Some(v) if !v.is_empty() => {
                self.start_element_named(name)?;
                self.characters_str(v)?;
                self.end_element_named(name)
            }
            _ => Ok(()),
        }
    }
}

/// Events not overridden here (prefix mappings, the locator) go to the
/// [`SafeContentHandler`] this handler extends in Java.
impl ContentHandler for XhtmlContentHandler<'_, '_> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut self.safe)
    }

    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(&self.safe)
    }

    /// Starts the document and maps the default namespace to XHTML, once.
    fn start_document(&mut self) -> SaxResult {
        if !self.document_started {
            self.document_started = true;
            self.safe.start_document()?;
            self.start_prefix_mapping("", XHTML)?;
        }
        Ok(())
    }

    /// Closes `<body>` (or `<frameset>`) and `<html>`, writing the head
    /// first if no content came.
    fn end_document(&mut self) -> SaxResult {
        self.flush_held()?;
        self.lazy_end_head(self.use_frameset)?;
        if self.use_frameset {
            self.safe.end_element(XHTML, "frameset", "frameset")?;
        } else {
            self.safe.end_element(XHTML, "body", "body")?;
        }
        self.safe.end_element(XHTML, "html", "html")?;
        self.end_prefix_mapping("")?;
        self.safe.end_document()
    }

    fn start_element(
        &mut self,
        uri: &str,
        local: &str,
        name: &str,
        attributes: &Attributes,
    ) -> SaxResult {
        if name == "frameset" {
            return self.lazy_end_head(true);
        }
        if AUTO.contains(&name) {
            return Ok(());
        }
        if HEAD.contains(&name) {
            self.lazy_start_head()?;
        } else {
            self.lazy_end_head(false)?;
        }
        if TRIMMED_INLINE.contains(&name) {
            self.pending_starts.push((
                uri.to_string(),
                local.to_string(),
                name.to_string(),
                attributes.clone(),
            ));
            return Ok(());
        }
        self.flush_held()?;
        if uri == XHTML && INDENT.contains(&name) {
            self.ignorable_whitespace("\t")?;
        }
        self.safe.start_element(uri, local, name, attributes)
    }

    fn end_element(&mut self, uri: &str, local: &str, name: &str) -> SaxResult {
        if AUTO.contains(&name) {
            return Ok(());
        }
        let trimmed = TRIMMED_INLINE.contains(&name);
        if trimmed {
            match self.pending_starts.last() {
                // an empty inline element: dropped with its start
                Some((_, _, n, _)) if n == name => {
                    self.pending_starts.pop();
                    return Ok(());
                }
                // held trailing whitespace goes out after the end tag
                None => {
                    self.safe.end_element(uri, local, name)?;
                    self.open_trimmed = (self.open_trimmed - 1).max(0);
                    return Ok(());
                }
                Some(_) => {}
            }
        }
        self.flush_held()?;
        self.safe.end_element(uri, local, name)?;
        if trimmed {
            self.open_trimmed = (self.open_trimmed - 1).max(0);
        }
        if uri == XHTML && ENDLINE.contains(&name) {
            self.newline()?;
        }
        Ok(())
    }

    fn characters(&mut self, ch: &str) -> SaxResult {
        self.lazy_end_head(self.use_frameset)?;
        if self.pending_starts.is_empty()
            && self.open_trimmed == 0
            && self.held_whitespace.is_empty()
        {
            return self.safe.characters(ch);
        }
        let first = ch
            .char_indices()
            .find(|&(_, c)| !is_whitespace(c))
            .map_or(ch.len(), |(i, _)| i);
        if first == ch.len() {
            if self.pending_starts.is_empty() && self.open_trimmed == 0 {
                self.flush_held()?;
                return self.safe.characters(ch);
            }
            self.held_whitespace.push_str(ch);
            return Ok(());
        }
        self.held_whitespace.push_str(&ch[..first]);
        self.flush_held()?;
        let last = if self.open_trimmed > 0 {
            ch.trim_end_matches(is_whitespace).len()
        } else {
            ch.len()
        };
        self.safe.characters(&ch[first..last])?;
        self.held_whitespace.push_str(&ch[last..]);
        Ok(())
    }

    fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
        self.flush_held()?;
        self.safe.ignorable_whitespace(ch)
    }

    fn processing_instruction(&mut self, target: &str, data: &str) -> SaxResult {
        self.flush_held()?;
        self.safe.processing_instruction(target, data)
    }

    fn skipped_entity(&mut self, name: &str) -> SaxResult {
        self.flush_held()?;
        self.safe.skipped_entity(name)
    }
}

/// No metadata: the placeholder [`XhtmlContentHandler::with_shared_metadata`]
/// replaces.
static EMPTY: std::sync::LazyLock<Metadata> = std::sync::LazyLock::new(Metadata::new);

/// The metadata the head is written from.
enum HeadMetadata<'m> {
    Borrowed(&'m Metadata),
    Shared(Rc<RefCell<Metadata>>),
}

impl<'m> HeadMetadata<'m> {
    /// The metadata as it is now.
    fn get(&self) -> Cow<'m, Metadata> {
        match self {
            HeadMetadata::Borrowed(m) => Cow::Borrowed(*m),
            HeadMetadata::Shared(m) => Cow::Owned(m.borrow().clone()),
        }
    }
}
