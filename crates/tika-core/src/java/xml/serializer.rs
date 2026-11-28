// SPDX-License-Identifier: Apache-2.0

//! The JDK's identity `TransformerHandler` writing to a stream: what
//! `SAXTransformerFactory.newTransformerHandler()` with `setResult(new
//! StreamResult(out))` produces for the `xml` and `html` output methods.
//! A port of the parts of the JDK's Xalan serializer
//! (`com.sun.org.apache.xml.internal.serializer.ToStream`, `ToXMLStream`,
//! `ToHTMLStream`, `NamespaceMappings`, `CharInfo`) that SAX
//! `ContentHandler` events reach. Tika's CLI writes `-x` and `-h` through
//! it.
//!
//! Kept from the JDK:
//! - start tags stay open until the next event, so an element with no
//!   content is written `<x/>`; an empty `characters` call does not close
//!   one;
//! - the XML declaration has no line break after it, even when indenting;
//! - escaping: text gets `&amp; &lt; &gt;` and `&#13;`; attributes also
//!   `&quot;` and `&#9; &#10; &#13;` (the `html` method writes `<`, `>`, tabs
//!   and line breaks in attributes as is, and its 192 named entities, such
//!   as `&eacute;`, in text and attributes); DEL and C1 controls in text,
//!   characters the encoding lacks, and (outside `html` attributes)
//!   characters beyond the BMP become `&#N;`; other C0 controls are an
//!   error;
//! - indenting (`indent=yes`) by 4 spaces per element: text is buffered
//!   until the next tag; a text node is put on its own line only when it
//!   is not its parent's first child, with its leading line breaks
//!   dropped; an end tag gets its own line unless its element held only
//!   text; the document ends with a line break unless it ends in text.
//!   While text is buffered, a namespace declaration (`startPrefixMapping`)
//!   is lost. The `html` method never puts text on its own line;
//! - namespace declarations become `xmlns` attributes on the next element;
//!   an element whose namespace is not in scope declares it;
//! - processing instructions, including the ones that switch output
//!   escaping off and on.
//!
//! Elements without a namespace under the `html` method are written as
//! the `xml` method writes them: the JDK's HTML element table (void
//! elements, `script`/`style` raw text, block elements' indenting, URL
//! and boolean attributes, the `META` tag after `head`) is not ported.
//! Tika's XHTML is always in the XHTML namespace, which the JDK also
//! writes this way. Line breaks are `\n` (Java: `line.separator`).

use std::collections::HashMap;
use std::io;

use crate::error::TikaError;
use crate::java::io::{OutputStreamWriter, Writer};
use crate::java::xml::html_entities::HTML_ENTITIES;
use crate::sax::{Attributes, ContentHandler, SaxResult};

/// `OutputKeys.METHOD`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputMethod {
    Xml,
    Html,
}

const XHTML: &str = "http://www.w3.org/1999/xhtml";
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";
const INDENT_AMOUNT: usize = 4;
/// `Result.PI_DISABLE_OUTPUT_ESCAPING`, `PI_ENABLE_OUTPUT_ESCAPING`.
const PI_DISABLE_OUTPUT_ESCAPING: &str = "javax.xml.transform.disable-output-escaping";
const PI_ENABLE_OUTPUT_ESCAPING: &str = "javax.xml.transform.enable-output-escaping";

/// A buffered text node, as `ToStream.CharacterBuffer` holds it.
#[derive(Debug)]
struct Buffered {
    text: String,
    raw: bool,
}

/// `TransformerHandler` with a `StreamResult`: SAX events in, serialized
/// bytes out.
pub struct TransformerHandler<W: io::Write> {
    out: OutputStreamWriter<W>,
    /// `OutputKeys.ENCODING` as given; the XML declaration repeats it.
    encoding: String,
    method: OutputMethod,
    /// `OutputKeys.INDENT`.
    indent: bool,
    /// `ExpandedTitleContentHandler` in front (see
    /// [`set_expanded_title`](Self::set_expanded_title)).
    expanded_title: bool,
    title_open: bool,
    need_start_document: bool,
    start_new_line: bool,
    is_prev_text: bool,
    preserve_space: bool,
    preserve_spaces: Vec<bool>,
    child_node_num: usize,
    child_node_nums: Vec<usize>,
    /// Open elements' qualified names; the depth is the length.
    elements: Vec<String>,
    start_tag_open: bool,
    /// The pending start tag's attributes, `(qName, value)`.
    attributes: Vec<(String, String)>,
    buffer: Vec<Buffered>,
    /// `disable-output-escaping` states.
    no_escaping: Vec<bool>,
    /// prefix → in-scope URIs (`NamespaceMappings`).
    namespaces: HashMap<String, Vec<String>>,
    /// `(prefix, declaration depth)`, innermost last.
    declarations: Vec<(String, usize)>,
}

impl<W: io::Write> std::fmt::Debug for TransformerHandler<W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TransformerHandler")
            .field("method", &self.method)
            .field("indent", &self.indent)
            .finish_non_exhaustive()
    }
}

/// `XMLChar.isInvalid` for XML 1.0, on a character the serializer reaches.
fn is_invalid(c: char) -> bool {
    !matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..)
}

/// `isCharacterInC0orC1Range`.
fn is_c0_or_c1(c: char) -> bool {
    matches!(c, '\u{1}'..='\u{8}' | '\u{B}' | '\u{C}' | '\u{E}'..='\u{1F}' | '\u{7F}'..='\u{9F}')
}

fn invalid_character(c: char) -> TikaError {
    TikaError::sax(format!(
        "An invalid XML character (Unicode: 0x{:x}) was found in the node's character data \
         content.",
        u32::from(c)
    ))
}

fn entity(c: char) -> Option<&'static str> {
    let code = u16::try_from(u32::from(c)).ok()?;
    HTML_ENTITIES
        .binary_search_by_key(&code, |(c, _)| *c)
        .ok()
        .map(|i| HTML_ENTITIES[i].1)
}

impl<W: io::Write> TransformerHandler<W> {
    /// `newTransformerHandler()` with `METHOD`, `INDENT` and, when given,
    /// `ENCODING` (default UTF-8). Fails on an encoding
    /// [`OutputStreamWriter`] does not know.
    pub fn new(
        out: W,
        method: OutputMethod,
        indent: bool,
        encoding: Option<&str>,
    ) -> io::Result<Self> {
        let out = match encoding {
            Some(e) => OutputStreamWriter::new(out, e)?,
            None => OutputStreamWriter::utf8(out),
        };
        let mut namespaces = HashMap::new();
        namespaces.insert(String::new(), vec![String::new()]);
        namespaces.insert("xml".to_string(), vec![XML_NS.to_string()]);
        Ok(TransformerHandler {
            out,
            encoding: encoding.unwrap_or("UTF-8").to_string(),
            method,
            indent,
            expanded_title: false,
            title_open: false,
            need_start_document: true,
            start_new_line: false,
            is_prev_text: false,
            preserve_space: false,
            preserve_spaces: Vec::new(),
            child_node_num: 0,
            child_node_nums: Vec::new(),
            elements: Vec::new(),
            start_tag_open: false,
            attributes: Vec::new(),
            buffer: Vec::new(),
            no_escaping: Vec::new(),
            namespaces,
            declarations: Vec::new(),
        })
    }

    /// Behave as behind Tika's `ExpandedTitleContentHandler`: an empty
    /// `characters` inside the XHTML `title` becomes Java's one-character
    /// call on an empty array. Unindented, that closes the start tag
    /// (`<title></title>`) before the swallowed exception; indented, the
    /// JDK buffers a U+0000 and the document fails on it.
    pub fn set_expanded_title(&mut self, expanded_title: bool) {
        self.expanded_title = expanded_title;
    }

    /// The stream, flushed.
    pub fn into_inner(mut self) -> io::Result<W> {
        self.out.flush()?;
        Ok(self.out.into_inner())
    }

    fn write(&mut self, s: &str) -> SaxResult {
        self.out.write_str(s).map_err(TikaError::from)
    }

    fn depth(&self) -> usize {
        self.elements.len()
    }

    fn html(&self) -> bool {
        self.method == OutputMethod::Html
    }

    /// `ToHTMLStream` disregards `xml:space`.
    fn should_format_output(&self) -> bool {
        self.indent && (self.html() || !self.preserve_space)
    }

    fn should_indent(&self) -> bool {
        self.should_format_output() && self.depth() > 0
    }

    /// `ToHTMLStream`: `&& m_isprevblock`, which only elements without a
    /// namespace set; text is never indented under `html`.
    fn should_indent_for_text(&self) -> bool {
        !self.html() && self.should_indent() && self.child_node_num > 1
    }

    fn indent_to(&mut self, depth: usize) -> SaxResult {
        if self.start_new_line {
            self.write("\n")?;
        }
        self.write(&" ".repeat(depth * INDENT_AMOUNT))
    }

    fn escaping(&self) -> bool {
        !self.no_escaping.last().copied().unwrap_or(false)
    }

    /// `EncodingInfo.isInEncoding`, and Java's lone-surrogate view of a
    /// supplementary character (never in the encoding as a `char`).
    fn escaping_not_needed(&self, c: char) -> bool {
        if (c as u32) < 127 {
            c >= ' ' || matches!(c, '\n' | '\r' | '\t')
        } else {
            (c as u32) < 0x10000 && self.out.can_encode(c)
        }
    }

    fn start_document_internal(&mut self) -> SaxResult {
        if !self.need_start_document {
            return Ok(());
        }
        self.need_start_document = false;
        self.start_new_line = false;
        if self.method == OutputMethod::Xml {
            let decl = format!("<?xml version=\"1.0\" encoding=\"{}\"?>", self.encoding);
            self.write(&decl)?;
        }
        Ok(())
    }

    fn flush_pending(&mut self) -> SaxResult {
        self.start_document_internal()?;
        if self.start_tag_open {
            self.close_start_tag()?;
            self.start_tag_open = false;
        }
        Ok(())
    }

    fn close_start_tag(&mut self) -> SaxResult {
        if self.start_tag_open {
            self.process_attributes()?;
            self.write(">")?;
        }
        Ok(())
    }

    fn process_attributes(&mut self) -> SaxResult {
        let attributes = std::mem::take(&mut self.attributes);
        for (name, value) in &attributes {
            self.write(" ")?;
            self.write(name)?;
            self.write("=\"")?;
            let escaped = if self.html() {
                self.html_attr(value)
            } else {
                self.xml_attr(value)?
            };
            self.write(&escaped)?;
            self.write("\"")?;
        }
        Ok(())
    }

    /// `ToStream.addAttributeAlways`: dropped while text is buffered.
    fn add_attribute_always(&mut self, q_name: &str, value: &str) {
        if !self.buffer.is_empty() {
            return;
        }
        match self.attributes.iter_mut().find(|(n, _)| n == q_name) {
            Some(a) => a.1 = value.to_string(),
            None => self
                .attributes
                .push((q_name.to_string(), value.to_string())),
        }
        if self.indent && q_name == "xml:space" {
            let preserve = match value {
                "preserve" => Some(true),
                "default" => Some(false),
                _ => None,
            };
            if let Some(p) = preserve {
                self.preserve_space = p;
                if let Some(top) = self.preserve_spaces.last_mut() {
                    *top = p;
                }
            }
        }
    }

    /// `NamespaceMappings.pushNamespace`.
    fn push_namespace(&mut self, prefix: &str, uri: &str, depth: usize) -> bool {
        if prefix.starts_with("xml") {
            return false;
        }
        let stack = self.namespaces.entry(prefix.to_string()).or_default();
        if stack.last().is_some_and(|u| u == uri) {
            return false;
        }
        stack.push(uri.to_string());
        self.declarations.push((prefix.to_string(), depth));
        true
    }

    /// `NamespaceMappings.popNamespaces`.
    fn pop_namespaces(&mut self, depth: usize) {
        while let Some((prefix, d)) = self.declarations.last() {
            if *d < depth {
                return;
            }
            if let Some(stack) = self.namespaces.get_mut(prefix) {
                stack.pop();
            }
            self.declarations.pop();
        }
    }

    fn lookup_namespace(&self, prefix: &str) -> Option<&str> {
        self.namespaces
            .get(prefix)
            .and_then(|s| s.last())
            .map(String::as_str)
    }

    /// `ToStream.startPrefixMapping(prefix, uri, true)`.
    fn declare(&mut self, prefix: &str, uri: &str) -> SaxResult {
        self.flush_pending()?;
        let depth = self.depth() + 1;
        if self.push_namespace(prefix, uri, depth) {
            if prefix.is_empty() {
                self.add_attribute_always("xmlns", uri);
            } else if !uri.is_empty() {
                self.add_attribute_always(&format!("xmlns:{prefix}"), uri);
            }
        }
        Ok(())
    }

    fn ensure_prefix_is_declared(&mut self, ns: &str, raw_name: &str) -> SaxResult {
        if ns.is_empty() {
            return Ok(());
        }
        let prefix = raw_name.split_once(':').map_or("", |(p, _)| p);
        if self.lookup_namespace(prefix) != Some(ns) {
            self.declare(prefix, ns)?;
            let name = if prefix.is_empty() {
                "xmlns".to_string()
            } else {
                format!("xmlns:{prefix}")
            };
            self.add_attribute_always(&name, ns);
        }
        Ok(())
    }

    /// `flushCharactersBuffer(false)`.
    fn flush_characters_buffer(&mut self) -> SaxResult {
        if !self.should_format_output() || self.buffer.is_empty() {
            self.buffer.clear();
            return Ok(());
        }
        let buffered = std::mem::take(&mut self.buffer);
        self.child_node_num += 1;
        let mut skip = false;
        if self.should_indent_for_text() {
            self.indent_to(self.depth())?;
            self.start_new_line = true;
            skip = true;
        }
        for b in &buffered {
            let text = if skip {
                let rest = b.text.trim_start_matches('\n');
                if rest.is_empty() {
                    continue;
                }
                skip = false;
                rest
            } else {
                b.text.as_str()
            };
            if b.raw {
                self.write(text)?;
                self.is_prev_text = true;
            } else {
                self.output_characters(text)?;
            }
        }
        Ok(())
    }

    /// `outputCharacters`: escaped text.
    fn output_characters(&mut self, s: &str) -> SaxResult {
        let html = self.html();
        let depth = self.depth();
        let mut out = String::with_capacity(s.len());
        for c in s.chars() {
            let clean = match c {
                '\n' => {
                    out.push('\n');
                    continue;
                }
                '&' | '<' | '>' | '\r' => false,
                ' '..='\u{7E}' | '\t' => true,
                _ if (c as u32) < 0x20 || c == '\u{7F}' => false,
                _ => {
                    !is_c0_or_c1(c) && self.escaping_not_needed(c) && !(html && entity(c).is_some())
                }
            };
            if clean {
                out.push(c);
                continue;
            }
            // accumDefaultEntity, then accumDefaultEscape
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                _ if html && entity(c).is_some() => {
                    out.push('&');
                    out.push_str(entity(c).expect("an entity"));
                    out.push(';');
                }
                _ if (c as u32) >= 0x10000 => out.push_str(&format!("&#{};", u32::from(c))),
                _ if is_invalid(c) => return Err(invalid_character(c)),
                // CR is a special text character; the rest have no entity
                _ if is_c0_or_c1(c)
                    || ((c == '\r' || !self.escaping_not_needed(c)) && depth > 0) =>
                {
                    out.push_str(&format!("&#{};", u32::from(c)))
                }
                _ => out.push(c),
            }
        }
        self.write(&out)?;
        self.is_prev_text = true;
        Ok(())
    }

    /// `ToStream.writeAttrString`.
    fn xml_attr(&self, value: &str) -> Result<String, TikaError> {
        let mut out = String::with_capacity(value.len());
        for c in value.chars() {
            let special = matches!(c, '"' | '&' | '<' | '>' | '\n' | '\r' | '\t');
            if self.escaping_not_needed(c) && !special {
                out.push(c);
                continue;
            }
            match c {
                '"' => out.push_str("&quot;"),
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                _ if (c as u32) >= 0x10000 => out.push_str(&format!("&#{};", u32::from(c))),
                _ if is_invalid(c) => return Err(invalid_character(c)),
                _ if is_c0_or_c1(c) || special || !self.escaping_not_needed(c) => {
                    out.push_str(&format!("&#{};", u32::from(c)))
                }
                _ => out.push(c),
            }
        }
        Ok(out)
    }

    /// `ToHTMLStream.writeAttrString`.
    fn html_attr(&self, value: &str) -> String {
        let mut out = String::with_capacity(value.len());
        let mut chars = value.chars().peekable();
        while let Some(c) = chars.next() {
            let special = entity(c).is_some() || matches!(c, '\n' | '\r');
            if (self.escaping_not_needed(c) && !special)
                || c == '<'
                || c == '>'
                || (c == '&' && chars.peek() == Some(&'{'))
            {
                out.push(c);
            } else if let Some(name) = entity(c) {
                out.push('&');
                out.push_str(name);
                out.push(';');
            } else if (c as u32) >= 0x10000 {
                if self.out.can_encode(c) {
                    out.push(c);
                } else {
                    out.push_str(&format!("&#{};", u32::from(c)));
                }
            } else if self.escaping_not_needed(c) {
                out.push(c);
            } else {
                out.push_str(&format!("&#{};", u32::from(c)));
            }
        }
        out
    }

    fn is_xhtml_title(uri: &str, local_name: &str) -> bool {
        local_name.eq_ignore_ascii_case("title") && uri == XHTML
    }
}

impl<W: io::Write> ContentHandler for TransformerHandler<W> {
    fn start_document(&mut self) -> SaxResult {
        self.title_open = false;
        self.start_document_internal()
    }

    fn end_document(&mut self) -> SaxResult {
        if self.indent {
            self.flush_characters_buffer()?;
        }
        self.flush_pending()?;
        if self.indent && !self.is_prev_text {
            self.write("\n")?;
        }
        self.out.flush().map_err(TikaError::from)
    }

    fn start_prefix_mapping(&mut self, prefix: &str, uri: &str) -> SaxResult {
        self.declare(prefix, uri)
    }

    fn end_prefix_mapping(&mut self, _prefix: &str) -> SaxResult {
        // the JDK pops declarations by element depth
        Ok(())
    }

    fn start_element(
        &mut self,
        uri: &str,
        local_name: &str,
        q_name: &str,
        atts: &Attributes,
    ) -> SaxResult {
        if self.indent {
            // ToHTMLStream counts the child, then hands a namespaced
            // element to ToStream, which counts it again
            if self.html() {
                self.child_node_num += 1;
                self.flush_characters_buffer()?;
            }
            self.child_node_num += 1;
            self.flush_characters_buffer()?;
        }
        self.start_document_internal()?;
        if self.start_tag_open {
            self.close_start_tag()?;
            self.start_tag_open = false;
        }
        self.ensure_prefix_is_declared(uri, q_name)?;
        if self.should_indent() && self.start_new_line {
            self.indent_to(self.depth())?;
        }
        self.start_new_line = true;
        self.write("<")?;
        self.write(q_name)?;
        if self.indent {
            self.preserve_space = self.preserve_spaces.last().copied().unwrap_or(false);
            self.preserve_spaces.push(self.preserve_space);
            self.child_node_nums.push(self.child_node_num);
            self.child_node_num = 0;
        }
        for i in 0..atts.get_length() {
            let name = atts.get_q_name(i).unwrap_or_default().to_string();
            let value = atts.get_value(i).unwrap_or_default().to_string();
            self.add_attribute_always(&name, &value);
        }
        self.elements.push(q_name.to_string());
        self.start_tag_open = true;
        self.is_prev_text = false;
        if self.expanded_title && Self::is_xhtml_title(uri, local_name) {
            self.title_open = true;
        }
        Ok(())
    }

    fn end_element(&mut self, uri: &str, local_name: &str, q_name: &str) -> SaxResult {
        if self.indent {
            self.flush_characters_buffer()?;
        }
        self.pop_namespaces(self.depth());
        if self.start_tag_open {
            self.process_attributes()?;
            self.write("/>")?;
        } else if self.should_indent() && (self.child_node_num > 1 || !self.is_prev_text) {
            self.indent_to(self.depth().saturating_sub(1))?;
            self.write("</")?;
            self.write(q_name)?;
            self.write(">")?;
        } else {
            self.write("</")?;
            self.write(q_name)?;
            self.write(">")?;
        }
        if self.indent {
            self.preserve_spaces.pop();
            self.preserve_space = self.preserve_spaces.last().copied().unwrap_or(false);
            self.child_node_num = self.child_node_nums.pop().unwrap_or(0);
            self.is_prev_text = false;
        }
        self.elements.pop();
        self.start_tag_open = false;
        if self.expanded_title && Self::is_xhtml_title(uri, local_name) {
            self.title_open = false;
        }
        Ok(())
    }

    fn characters(&mut self, ch: &str) -> SaxResult {
        // ExpandedTitleContentHandler's `characters(new char[0], 0, 1)`
        let hack = ch.is_empty() && self.expanded_title && self.title_open;
        if ch.is_empty() && !hack {
            return Ok(());
        }
        if self.start_tag_open {
            self.close_start_tag()?;
            self.start_tag_open = false;
        } else {
            self.start_document_internal()?;
        }
        let format = self.should_format_output();
        if hack {
            if format {
                // Arrays.copyOfRange pads the empty array with a U+0000
                self.buffer.push(Buffered {
                    text: "\0".to_string(),
                    raw: !self.escaping(),
                });
            }
            // unformatted, reading chars[0] throws before any output
            return Ok(());
        }
        if !self.escaping() {
            if format {
                self.buffer.push(Buffered {
                    text: ch.to_string(),
                    raw: true,
                });
            } else {
                self.write(ch)?;
                self.is_prev_text = true;
            }
            return Ok(());
        }
        if format {
            self.buffer.push(Buffered {
                text: ch.to_string(),
                raw: false,
            });
            Ok(())
        } else {
            self.output_characters(ch)
        }
    }

    fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
        if ch.is_empty() {
            return Ok(());
        }
        self.characters(ch)
    }

    fn processing_instruction(&mut self, target: &str, data: &str) -> SaxResult {
        if self.indent {
            self.child_node_num += 1;
            self.flush_characters_buffer()?;
        }
        self.flush_pending()?;
        if target == PI_DISABLE_OUTPUT_ESCAPING {
            self.no_escaping.push(true);
            return Ok(());
        }
        if target == PI_ENABLE_OUTPUT_ESCAPING {
            self.no_escaping.pop();
            return Ok(());
        }
        if self.should_indent() {
            self.indent_to(self.depth())?;
        }
        self.write("<?")?;
        self.write(target)?;
        if data
            .chars()
            .next()
            .is_some_and(|c| !crate::java::java_is_space_char(c))
        {
            self.write(" ")?;
        }
        if self.html() {
            self.write(data)?;
            self.write(">")?;
            if self.depth() == 0 {
                self.write("\n")?;
            }
        } else {
            // `?>` inside the data is broken up
            self.write(&data.replacen("?>", "? >", 1))?;
            self.write("?>")?;
        }
        self.start_new_line = true;
        Ok(())
    }
}
