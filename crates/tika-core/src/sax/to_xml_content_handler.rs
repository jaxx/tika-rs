// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.ToXMLContentHandler` and
//! `ToHTMLContentHandler`.

use std::collections::HashMap;
use std::io;

use crate::error::TikaError;
use crate::java::io::Writer;
use crate::java::util::JavaHashMap;
use crate::sax::{Attributes, ContentHandler, SaxResult, ToTextContentHandler};

/// One open element's namespace declarations (`uri -> prefix`), linked to
/// its parent's.
#[derive(Debug)]
struct ElementInfo {
    parent: Option<Box<ElementInfo>>,
    namespaces: HashMap<String, String>,
}

impl ElementInfo {
    /// `getPrefix(uri)`: the nearest declaration, `""` for no namespace,
    /// else `"Namespace <uri> not declared"`.
    fn get_prefix(&self, uri: &str) -> Result<&str, TikaError> {
        let mut e = Some(self);
        while let Some(info) = e {
            if let Some(p) = info.namespaces.get(uri) {
                return Ok(p);
            }
            e = info.parent.as_deref();
        }
        if uri.is_empty() {
            Ok("")
        } else {
            Err(TikaError::sax(format!("Namespace {uri} not declared")))
        }
    }

    fn get_q_name(&self, uri: &str, local_name: &str) -> Result<String, TikaError> {
        let prefix = self.get_prefix(uri)?;
        Ok(if prefix.is_empty() {
            local_name.to_string()
        } else {
            format!("{prefix}:{local_name}")
        })
    }
}

/// Serializes the events as XML: escapes `<`, `>`, `&` (and `"` in
/// attribute values), writes namespace declarations from
/// `startPrefixMapping` on the next element, and closes an element with no
/// content as `<x />`. With an encoding, `startDocument` writes an XML
/// declaration naming it.
#[derive(Debug)]
pub struct ToXmlContentHandler<'a> {
    text: ToTextContentHandler<'a>,
    /// Declarations for the next element, `uri -> prefix`, written in
    /// `HashMap` order.
    namespaces: JavaHashMap<String>,
    encoding: Option<String>,
    in_start_element: bool,
    current_element: Option<Box<ElementInfo>>,
}

impl Default for ToXmlContentHandler<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> ToXmlContentHandler<'a> {
    fn from_text(text: ToTextContentHandler<'a>, encoding: Option<String>) -> Self {
        ToXmlContentHandler {
            text,
            namespaces: JavaHashMap::new(),
            encoding,
            in_start_element: false,
            current_element: None,
        }
    }

    /// `new ToXMLContentHandler()`: into a string, no XML declaration.
    pub fn new() -> Self {
        Self::from_text(ToTextContentHandler::new(), None)
    }

    /// `new ToXMLContentHandler(encoding)`: into a string; the XML
    /// declaration names `encoding`.
    pub fn with_encoding(encoding: &str) -> Self {
        Self::from_text(ToTextContentHandler::new(), Some(encoding.to_string()))
    }

    /// `new ToXMLContentHandler(stream, encoding)`.
    pub fn with_stream(stream: impl io::Write + 'a, encoding: &str) -> io::Result<Self> {
        Ok(Self::from_text(
            ToTextContentHandler::with_stream(stream, encoding)?,
            Some(encoding.to_string()),
        ))
    }

    /// Into any writer, no XML declaration (Java reaches this through
    /// `ToTextContentHandler(Writer)` subclasses).
    pub fn with_writer(writer: impl Writer + 'a) -> Self {
        Self::from_text(ToTextContentHandler::with_writer(writer), None)
    }

    fn write(&mut self, s: &str) -> SaxResult {
        self.text.write_raw(s)
    }

    fn lazy_close_start_element(&mut self) -> SaxResult {
        if self.in_start_element {
            self.write(">")?;
            self.in_start_element = false;
        }
        Ok(())
    }

    /// `writeEscaped`: the text between entities goes out in pieces, as
    /// Java's does (it matters to a writer that fails).
    fn write_escaped(&mut self, s: &str, attribute: bool) -> SaxResult {
        let mut from = 0;
        for (pos, c) in s.char_indices() {
            let entity = match c {
                '<' => "lt",
                '>' => "gt",
                '&' => "amp",
                '"' if attribute => "quot",
                _ => continue,
            };
            self.write(&s[from..pos])?;
            self.write("&")?;
            self.write(entity)?;
            self.write(";")?;
            from = pos + 1;
        }
        self.write(&s[from..])
    }

    fn current(&self) -> &ElementInfo {
        self.current_element
            .as_deref()
            .expect("startElement was called")
    }
}

impl ContentHandler for ToXmlContentHandler<'_> {
    fn start_document(&mut self) -> SaxResult {
        if let Some(encoding) = self.encoding.clone() {
            self.write("<?xml version=\"1.0\" encoding=\"")?;
            self.write(&encoding)?;
            self.write("\"?>\n")?;
        }
        self.current_element = None;
        self.namespaces.clear();
        Ok(())
    }

    fn start_prefix_mapping(&mut self, prefix: &str, uri: &str) -> SaxResult {
        // Java: a mapping the current element already has is dropped; a
        // getPrefix failure is ignored.
        if let Some(e) = &self.current_element
            && e.get_prefix(uri).is_ok_and(|p| p == prefix)
        {
            return Ok(());
        }
        self.namespaces.put(uri, prefix.to_string());
        Ok(())
    }

    fn start_element(
        &mut self,
        uri: &str,
        local_name: &str,
        _q: &str,
        atts: &Attributes,
    ) -> SaxResult {
        self.lazy_close_start_element()?;
        let namespaces = self
            .namespaces
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect();
        self.current_element = Some(Box::new(ElementInfo {
            parent: self.current_element.take(),
            namespaces,
        }));
        self.write("<")?;
        let name = self.current().get_q_name(uri, local_name)?;
        self.write(&name)?;
        for i in 0..atts.get_length() {
            self.write(" ")?;
            let name = self.current().get_q_name(
                atts.get_uri(i).unwrap_or_default(),
                atts.get_local_name(i).unwrap_or_default(),
            )?;
            self.write(&name)?;
            self.write("=")?;
            self.write("\"")?;
            self.write_escaped(atts.get_value(i).unwrap_or_default(), true)?;
            self.write("\"")?;
        }
        let declarations: Vec<(String, String)> = self
            .namespaces
            .iter()
            .map(|(uri, prefix)| (uri.to_string(), prefix.clone()))
            .collect();
        for (uri, prefix) in declarations {
            self.write(" ")?;
            self.write("xmlns")?;
            if !prefix.is_empty() {
                self.write(":")?;
                self.write(&prefix)?;
            }
            self.write("=")?;
            self.write("\"")?;
            self.write_escaped(&uri, true)?;
            self.write("\"")?;
        }
        self.namespaces.clear();
        self.in_start_element = true;
        Ok(())
    }

    fn end_element(&mut self, _uri: &str, _local_name: &str, q_name: &str) -> SaxResult {
        if self.in_start_element {
            self.write(" />")?;
            self.in_start_element = false;
        } else {
            self.write("</")?;
            self.write(q_name)?;
            self.write(">")?;
        }
        self.namespaces.clear();
        // Java: currentElement = currentElement.parent (a NullPointerException
        // without an open element).
        let current = self.current_element.take().unwrap_or_else(|| {
            panic!("Cannot read field \"parent\" because \"this.currentElement\" is null")
        });
        self.current_element = current.parent;
        Ok(())
    }

    fn characters(&mut self, ch: &str) -> SaxResult {
        self.lazy_close_start_element()?;
        self.write_escaped(ch, false)
    }

    fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
        // Java: ToTextContentHandler.ignorableWhitespace calls the
        // (overridden) characters.
        self.characters(ch)
    }

    fn end_document(&mut self) -> SaxResult {
        self.text.end_document()
    }

    fn as_string(&self) -> String {
        self.text.as_string()
    }
}

/// HTML void elements: closed with `>` alone.
const EMPTY_ELEMENTS: [&str; 13] = [
    "area", "base", "basefont", "br", "col", "frame", "hr", "img", "input", "isindex", "link",
    "meta", "param",
];

/// [`ToXmlContentHandler`] for HTML: no XML declaration, void elements as
/// `<br>`, other empty elements as `<p></p>`.
#[derive(Debug, Default)]
pub struct ToHtmlContentHandler<'a> {
    xml: ToXmlContentHandler<'a>,
}

impl<'a> ToHtmlContentHandler<'a> {
    /// `new ToHTMLContentHandler()`: into a string.
    pub fn new() -> Self {
        ToHtmlContentHandler {
            xml: ToXmlContentHandler::new(),
        }
    }

    /// `new ToHTMLContentHandler(stream, encoding)`.
    pub fn with_stream(stream: impl io::Write + 'a, encoding: &str) -> io::Result<Self> {
        Ok(ToHtmlContentHandler {
            xml: ToXmlContentHandler::with_stream(stream, encoding)?,
        })
    }

    /// Into any writer.
    pub fn with_writer(writer: impl Writer + 'a) -> Self {
        ToHtmlContentHandler {
            xml: ToXmlContentHandler::with_writer(writer),
        }
    }
}

/// Java's subclassing: every event not overridden here is the XML
/// handler's (reached through `delegate`; errors pass straight through).
impl ContentHandler for ToHtmlContentHandler<'_> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut self.xml)
    }

    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(&self.xml)
    }

    /// Writes nothing and, unlike the XML handler, resets nothing.
    fn start_document(&mut self) -> SaxResult {
        Ok(())
    }

    fn end_element(&mut self, uri: &str, local_name: &str, q_name: &str) -> SaxResult {
        if self.xml.in_start_element {
            self.xml.write(">")?;
            self.xml.in_start_element = false;
            if EMPTY_ELEMENTS.contains(&local_name) {
                // Java returns without popping the element: later
                // prefix lookups still see its declarations.
                self.xml.namespaces.clear();
                return Ok(());
            }
        }
        self.xml.end_element(uri, local_name, q_name)
    }
}
