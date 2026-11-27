// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.XmlRootExtractor`.
//!
//! Java runs a namespace-aware, non-validating SAX parser (external DTDs
//! not loaded) and aborts at the first `startElement`. Any error before
//! that means "no root". Here a scanner over the prolog applies the same
//! well-formedness checks up to the end of the root start tag:
//!
//! - encoding: BOM or `<?xm` autodetection, then the declared encoding;
//! - the XML declaration only at the very start, with a supported version;
//! - comments, processing instructions (no `xml` target), one DOCTYPE
//!   (its internal subset is skipped, external parts are never loaded);
//! - only whitespace as text, only legal XML characters;
//! - the root start tag: names, quoted attribute values without `<`,
//!   well-formed references, no duplicate attributes, bound prefixes.

use std::io::Read;

use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};

/// `javax.xml.namespace.QName` as the extractor returns it: the root
/// element's namespace URI (`""` for none) and local name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct QName {
    pub namespace_uri: String,
    pub local_part: String,
}

impl QName {
    pub fn new(namespace_uri: &str, local_part: &str) -> Self {
        QName {
            namespace_uri: namespace_uri.to_string(),
            local_part: local_part.to_string(),
        }
    }
}

/// Why a scan found no root.
#[derive(Debug, PartialEq, Eq)]
enum Failure {
    /// A well-formedness error or the end of input.
    NotXml,
    /// Bytes the encoding cannot decode (Java's `CharConversionException`).
    Malformed,
}

/// Extracts the root element of an XML document.
#[derive(Debug, Default, Clone, Copy)]
pub struct XmlRootExtractor;

impl XmlRootExtractor {
    pub fn new() -> Self {
        XmlRootExtractor
    }

    /// `extractRootElement(byte[])`. Undecodable bytes before the root is
    /// found (a truncated or mis-encoded file, TIKA-3596) make it retry on
    /// the first half of the data, rounded down to even, until it is empty.
    pub fn extract_root_element(&self, data: &[u8]) -> Option<QName> {
        let mut data = data;
        loop {
            match scan(data) {
                Ok(root) => return Some(root),
                Err(Failure::NotXml) => return None,
                Err(Failure::Malformed) => {
                    let mut new_len = data.len() / 2;
                    if new_len % 2 == 1 {
                        new_len -= 1;
                    }
                    if new_len == 0 {
                        return None;
                    }
                    data = &data[..new_len];
                }
            }
        }
    }

    /// `extractRootElement(InputStream)`: no retry on undecodable bytes.
    /// Deviation: reads the whole stream first (Java's parser stops
    /// reading at the root).
    pub fn extract_root_element_from(&self, mut stream: impl Read) -> Option<QName> {
        let mut data = Vec::new();
        stream.read_to_end(&mut data).ok()?;
        scan(&data).ok()
    }
}

/// The text of the document as far as it decodes, and whether decoding
/// stopped at undecodable bytes.
struct Decoded {
    text: Vec<char>,
    malformed: bool,
}

/// UTF-8 decoding that stops at the first invalid or truncated sequence
/// (Xerces' `UTF8Reader` throws there).
fn decode_utf8_strict(bytes: &[u8]) -> Decoded {
    match std::str::from_utf8(bytes) {
        Ok(s) => Decoded {
            text: s.chars().collect(),
            malformed: false,
        },
        Err(e) => {
            let valid = std::str::from_utf8(&bytes[..e.valid_up_to()]).unwrap();
            Decoded {
                text: valid.chars().collect(),
                malformed: true,
            }
        }
    }
}

/// US-ASCII decoding that stops at the first byte >= 0x80 (Xerces'
/// `ASCIIReader` throws there).
fn decode_ascii_strict(bytes: &[u8]) -> Decoded {
    let end = bytes.iter().position(|&b| b >= 0x80).unwrap_or(bytes.len());
    Decoded {
        text: bytes[..end].iter().map(|&b| char::from(b)).collect(),
        malformed: end < bytes.len(),
    }
}

fn decode_lossy(encoding: &'static Encoding, bytes: &[u8]) -> Decoded {
    let (s, _) = encoding.decode_without_bom_handling(bytes);
    Decoded {
        text: s.chars().collect(),
        malformed: false,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Family {
    /// ASCII-compatible: the declaration picks the encoding.
    Ascii,
    Utf16Be,
    Utf16Le,
}

/// Xerces' autodetection: BOM, then the first four bytes of `<?xm`.
/// `None` for encodings not supported here (UCS-4, EBCDIC).
fn autodetect(data: &[u8]) -> Option<(Family, usize)> {
    let b = |i: usize| data.get(i).copied();
    match (b(0), b(1), b(2), b(3)) {
        (Some(0xEF), Some(0xBB), Some(0xBF), _) => Some((Family::Ascii, 3)),
        (Some(0x00), Some(0x00), Some(0xFE), Some(0xFF))
        | (Some(0xFF), Some(0xFE), Some(0x00), Some(0x00))
        | (Some(0x00), Some(0x00), Some(0x00), Some(0x3C))
        | (Some(0x3C), Some(0x00), Some(0x00), Some(0x00))
        | (Some(0x4C), Some(0x6F), Some(0xA7), Some(0x94)) => None,
        (Some(0xFE), Some(0xFF), _, _) => Some((Family::Utf16Be, 2)),
        (Some(0xFF), Some(0xFE), _, _) => Some((Family::Utf16Le, 2)),
        (Some(0x00), Some(0x3C), Some(0x00), Some(0x3F)) => Some((Family::Utf16Be, 0)),
        (Some(0x3C), Some(0x00), Some(0x3F), Some(0x00)) => Some((Family::Utf16Le, 0)),
        _ => Some((Family::Ascii, 0)),
    }
}

/// The `encoding` pseudo-attribute of a leading XML declaration, read
/// from ASCII-compatible bytes.
fn declared_encoding(bytes: &[u8]) -> Option<String> {
    let head = &bytes[..bytes.len().min(1024)];
    if !head.starts_with(b"<?xml") {
        return None;
    }
    let end = head.windows(2).position(|w| w == b"?>")?;
    let decl = String::from_utf8_lossy(&head[..end]);
    let at = decl.find("encoding")?;
    let rest = decl[at + "encoding".len()..].trim_start();
    let rest = rest.strip_prefix('=')?.trim_start();
    let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let rest = &rest[1..];
    Some(rest[..rest.find(quote)?].to_string())
}

fn decode(data: &[u8]) -> Result<Decoded, Failure> {
    let (family, bom) = autodetect(data).ok_or(Failure::NotXml)?;
    let bytes = &data[bom..];
    match family {
        Family::Utf16Be => Ok(decode_lossy(UTF_16BE, bytes)),
        Family::Utf16Le => Ok(decode_lossy(UTF_16LE, bytes)),
        Family::Ascii => {
            let Some(label) = declared_encoding(bytes) else {
                return Ok(decode_utf8_strict(bytes));
            };
            let lower = label.to_ascii_lowercase();
            if lower == "utf-8" || lower == "utf8" {
                return Ok(decode_utf8_strict(bytes));
            }
            if lower == "us-ascii" || lower == "ascii" {
                return Ok(decode_ascii_strict(bytes));
            }
            match Encoding::for_label(label.as_bytes()) {
                // UTF-16 declared over 8-bit bytes, or an unknown name:
                // Java fails the parse.
                Some(e) if e == UTF_16BE || e == UTF_16LE => Err(Failure::NotXml),
                Some(e) if e == UTF_8 => Ok(decode_utf8_strict(bytes)),
                Some(e) if e.name() == "replacement" => Err(Failure::NotXml),
                Some(e) => Ok(decode_lossy(e, bytes)),
                None => Err(Failure::NotXml),
            }
        }
    }
}

/// XML 1.0 `Char`.
fn is_xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..)
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

/// XML 1.0 (5th edition) `NameStartChar`.
fn is_name_start(c: char) -> bool {
    matches!(c,
        ':' | 'A'..='Z' | '_' | 'a'..='z' | '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}'
        | '\u{F8}'..='\u{2FF}' | '\u{370}'..='\u{37D}' | '\u{37F}'..='\u{1FFF}'
        | '\u{200C}'..='\u{200D}' | '\u{2070}'..='\u{218F}' | '\u{2C00}'..='\u{2FEF}'
        | '\u{3001}'..='\u{D7FF}' | '\u{F900}'..='\u{FDCF}' | '\u{FDF0}'..='\u{FFFD}'
        | '\u{10000}'..='\u{EFFFF}')
}

fn is_name_char(c: char) -> bool {
    is_name_start(c)
        || matches!(c, '-' | '.' | '0'..='9' | '\u{B7}' | '\u{300}'..='\u{36F}' | '\u{203F}'..='\u{2040}')
}

const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";
const XMLNS_NS: &str = "http://www.w3.org/2000/xmlns/";

struct Scanner {
    text: Vec<char>,
    pos: usize,
    /// Running out of text here means undecodable bytes, not EOF.
    malformed: bool,
    /// General entities declared in the internal subset, with the
    /// replacement text of internal ones (`None`: external).
    entities: Vec<(String, Option<String>)>,
    /// The DOCTYPE names an external subset, so undeclared entities are not
    /// a well-formedness error (Xerces' `fHasExternalDTD`; a parameter
    /// entity reference does not count).
    external_subset: bool,
}

type Scan<T> = Result<T, Failure>;

impl Scanner {
    /// The end of the decoded text: EOF, or the undecodable bytes.
    fn end(&self) -> Failure {
        if self.malformed {
            Failure::Malformed
        } else {
            Failure::NotXml
        }
    }

    fn peek(&self) -> Option<char> {
        self.text.get(self.pos).copied()
    }

    fn at(&self, s: &str) -> bool {
        s.chars()
            .enumerate()
            .all(|(k, c)| self.text.get(self.pos + k) == Some(&c))
    }

    /// Like `at`, but a prefix of `s` running into the end of the text is
    /// the end (more input might have matched).
    fn at_or_end(&self, s: &str) -> Scan<bool> {
        let mut i = self.pos;
        for c in s.chars() {
            match self.text.get(i) {
                None => return Err(self.end()),
                Some(&t) if t != c => return Ok(false),
                _ => i += 1,
            }
        }
        Ok(true)
    }

    fn next(&mut self) -> Scan<char> {
        let c = self.peek().ok_or_else(|| self.end())?;
        if !is_xml_char(c) {
            return Err(Failure::NotXml);
        }
        self.pos += 1;
        Ok(c)
    }

    fn expect(&mut self, s: &str) -> Scan<()> {
        for want in s.chars() {
            if self.next()? != want {
                return Err(Failure::NotXml);
            }
        }
        Ok(())
    }

    /// `S?`; returns whether any space was skipped.
    fn skip_space(&mut self) -> Scan<bool> {
        let start = self.pos;
        loop {
            match self.peek() {
                Some(c) if is_space(c) => self.pos += 1,
                Some(_) => return Ok(self.pos > start),
                None => return Err(self.end()),
            }
        }
    }

    fn name(&mut self) -> Scan<String> {
        let first = self.next()?;
        if !is_name_start(first) {
            return Err(Failure::NotXml);
        }
        let mut name = String::from(first);
        loop {
            match self.peek() {
                Some(c) if is_name_char(c) => {
                    self.pos += 1;
                    name.push(c);
                }
                Some(_) => return Ok(name),
                None => return Err(self.end()),
            }
        }
    }

    /// A quoted literal (no checks on its content beyond legal chars).
    fn quoted(&mut self) -> Scan<String> {
        let quote = self.next()?;
        if quote != '"' && quote != '\'' {
            return Err(Failure::NotXml);
        }
        let mut value = String::new();
        loop {
            let c = self.next()?;
            if c == quote {
                return Ok(value);
            }
            value.push(c);
        }
    }

    /// Skips to just after `end`.
    fn skip_past(&mut self, end: &str) -> Scan<String> {
        let mut skipped = String::new();
        loop {
            if self.at_or_end(end)? {
                self.pos += end.chars().count();
                return Ok(skipped);
            }
            skipped.push(self.next()?);
        }
    }

    /// `<?xml ...?>` at the very start: version, then optional encoding
    /// and standalone.
    fn xml_decl(&mut self) -> Scan<()> {
        self.expect("<?xml")?;
        if !self.skip_space()? {
            return Err(Failure::NotXml);
        }
        self.expect("version")?;
        self.eq()?;
        let version = self.quoted()?;
        if version != "1.0" && version != "1.1" {
            return Err(Failure::NotXml);
        }
        let mut spaced = self.skip_space()?;
        if spaced && self.at("encoding") {
            self.expect("encoding")?;
            self.eq()?;
            let enc = self.quoted()?;
            let mut chars = enc.chars();
            if !chars.next().is_some_and(|c| c.is_ascii_alphabetic())
                || !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
            {
                return Err(Failure::NotXml);
            }
            spaced = self.skip_space()?;
        }
        if spaced && self.at("standalone") {
            self.expect("standalone")?;
            self.eq()?;
            let sd = self.quoted()?;
            if sd != "yes" && sd != "no" {
                return Err(Failure::NotXml);
            }
            self.skip_space()?;
        }
        self.expect("?>")
    }

    fn eq(&mut self) -> Scan<()> {
        self.skip_space()?;
        self.expect("=")?;
        self.skip_space()?;
        Ok(())
    }

    /// `<!--` already matched.
    fn comment(&mut self) -> Scan<()> {
        self.expect("<!--")?;
        loop {
            if self.at_or_end("--")? {
                self.pos += 2;
                // "--" must close the comment
                return self.expect(">");
            }
            self.next()?;
        }
    }

    /// `<?` already matched: a processing instruction.
    fn pi(&mut self) -> Scan<()> {
        self.expect("<?")?;
        let target = self.name()?;
        if target.eq_ignore_ascii_case("xml") {
            return Err(Failure::NotXml);
        }
        if self.at_or_end("?>")? {
            self.pos += 2;
            return Ok(());
        }
        if !self.skip_space()? {
            return Err(Failure::NotXml);
        }
        self.skip_past("?>").map(|_| ())
    }

    /// `<!DOCTYPE` Name (ExternalID)? S? ([ intSubset ] S?)? `>`.
    fn doctype(&mut self) -> Scan<()> {
        self.expect("<!DOCTYPE")?;
        if !self.skip_space()? {
            return Err(Failure::NotXml);
        }
        self.name()?;
        let spaced = self.skip_space()?;
        if spaced && (self.at("SYSTEM") || self.at("PUBLIC")) {
            let public = self.at("PUBLIC");
            self.pos += 6;
            if !self.skip_space()? {
                return Err(Failure::NotXml);
            }
            self.quoted()?;
            if public {
                if !self.skip_space()? {
                    return Err(Failure::NotXml);
                }
                self.quoted()?;
            }
            self.external_subset = true;
            self.skip_space()?;
        }
        if self.peek() == Some('[') {
            self.pos += 1;
            self.internal_subset()?;
            self.skip_space()?;
        }
        self.expect(">")
    }

    /// Skips the internal subset up to `]`, recording entity names.
    fn internal_subset(&mut self) -> Scan<()> {
        loop {
            self.skip_space()?;
            if self.at_or_end("]")? {
                self.pos += 1;
                return Ok(());
            }
            if self.at_or_end("<!--")? {
                self.comment()?;
            } else if self.at_or_end("<?")? {
                self.pi()?;
            } else if self.at_or_end("%")? {
                // a parameter entity reference
                self.pos += 1;
                self.name()?;
                self.expect(";")?;
            } else if self.at_or_end("<!")? {
                self.markup_decl()?;
            } else {
                return Err(Failure::NotXml);
            }
        }
    }

    /// `<!ELEMENT|ATTLIST|ENTITY|NOTATION ... >`, quotes respected.
    fn markup_decl(&mut self) -> Scan<()> {
        self.expect("<!")?;
        let keyword = self.name()?;
        if !matches!(
            keyword.as_str(),
            "ELEMENT" | "ATTLIST" | "ENTITY" | "NOTATION"
        ) {
            return Err(Failure::NotXml);
        }
        if keyword == "ENTITY" {
            if !self.skip_space()? {
                return Err(Failure::NotXml);
            }
            if self.peek() == Some('%') {
                self.pos += 1;
            } else {
                let name = self.name()?;
                self.skip_space()?;
                let value = match self.peek() {
                    // character references are replaced at declaration
                    Some('"' | '\'') => Some(expand_char_refs(&self.quoted()?)?),
                    _ => None,
                };
                self.entities.push((name, value));
            }
        }
        loop {
            match self.peek() {
                None => return Err(self.end()),
                Some('"' | '\'') => {
                    self.quoted()?;
                }
                Some('>') => {
                    self.pos += 1;
                    return Ok(());
                }
                Some(_) => {
                    self.next()?;
                }
            }
        }
    }

    /// Attribute-value normalization: references expanded (internal
    /// entities recursively), white space chars to spaces.
    fn normalize(&self, value: &str, depth: usize) -> Scan<String> {
        if depth > 16 {
            // a recursive entity
            return Err(Failure::NotXml);
        }
        let white = |c: char| {
            if matches!(c, '\t' | '\n' | '\r') {
                ' '
            } else {
                c
            }
        };
        let mut out = String::new();
        let mut i = 0;
        while let Some(amp) = value[i..].find('&') {
            let at = i + amp;
            out.extend(value[i..at].chars().map(white));
            let end = self.check_reference(value, at)?;
            let body = &value[at + 1..end - 1];
            match body {
                "lt" => out.push('<'),
                "gt" => out.push('>'),
                "amp" => out.push('&'),
                "apos" => out.push('\''),
                "quot" => out.push('"'),
                _ if body.starts_with('#') => {
                    let code = match body.strip_prefix("#x") {
                        Some(hex) => u32::from_str_radix(hex, 16).ok(),
                        None => body[1..].parse().ok(),
                    };
                    out.extend(code.and_then(char::from_u32));
                }
                _ => match self.entities.iter().find(|(n, _)| n == body) {
                    Some((_, Some(text))) => {
                        if text.contains('<') {
                            return Err(Failure::NotXml);
                        }
                        out.push_str(&self.normalize(text, depth + 1)?);
                    }
                    // an external entity in an attribute value
                    Some((_, None)) => return Err(Failure::NotXml),
                    // undeclared but excused by an external subset: Xerces
                    // reports it and expands it to nothing
                    None => {}
                },
            }
            i = end;
        }
        out.extend(value[i..].chars().map(white));
        Ok(out)
    }

    /// A `&...;` reference inside an attribute value.
    fn check_reference(&self, value: &str, at: usize) -> Scan<usize> {
        let rest = &value[at + 1..];
        let end = rest.find(';').ok_or(Failure::NotXml)?;
        let body = &rest[..end];
        if let Some(num) = body.strip_prefix('#') {
            let code = if let Some(hex) = num.strip_prefix('x') {
                if hex.is_empty() || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Err(Failure::NotXml);
                }
                u32::from_str_radix(hex, 16).ok()
            } else {
                if num.is_empty() || !num.chars().all(|c| c.is_ascii_digit()) {
                    return Err(Failure::NotXml);
                }
                num.parse::<u32>().ok()
            };
            if !code.and_then(char::from_u32).is_some_and(is_xml_char) {
                return Err(Failure::NotXml);
            }
        } else {
            let mut chars = body.chars();
            if !chars.next().is_some_and(is_name_start) || !chars.all(is_name_char) {
                return Err(Failure::NotXml);
            }
            let declared = matches!(body, "lt" | "gt" | "amp" | "apos" | "quot")
                || self.entities.iter().any(|(e, _)| e == body);
            if !declared && !self.external_subset {
                return Err(Failure::NotXml);
            }
        }
        Ok(at + 1 + end + 1)
    }

    /// The root start tag (`<` already seen) and its namespace.
    fn root(&mut self) -> Scan<QName> {
        self.expect("<")?;
        let element = self.name()?;
        let mut attributes: Vec<(String, String)> = Vec::new();
        loop {
            let spaced = self.skip_space()?;
            match self.peek() {
                Some('>') => break,
                Some('/') => {
                    self.pos += 1;
                    self.expect(">")?;
                    break;
                }
                Some(_) if spaced => {
                    let name = self.name()?;
                    self.eq()?;
                    let value = self.quoted()?;
                    if value.contains('<') {
                        return Err(Failure::NotXml);
                    }
                    let value = self.normalize(&value, 0)?;
                    if attributes.iter().any(|(n, _)| *n == name) {
                        return Err(Failure::NotXml);
                    }
                    attributes.push((name, value));
                }
                Some(_) => return Err(Failure::NotXml),
                None => return Err(self.end()),
            }
        }
        resolve_namespace(&element, &attributes)
    }
}

/// An entity value literal with its `&#...;` references replaced; other
/// references stay for expansion where the entity is used.
fn expand_char_refs(literal: &str) -> Scan<String> {
    let mut out = String::new();
    let mut rest = literal;
    while let Some(at) = rest.find("&#") {
        out.push_str(&rest[..at]);
        let end = rest[at..].find(';').ok_or(Failure::NotXml)? + at;
        let body = &rest[at + 2..end];
        let code = match body.strip_prefix('x') {
            Some(hex) if !hex.is_empty() && hex.chars().all(|c| c.is_ascii_hexdigit()) => {
                u32::from_str_radix(hex, 16).ok()
            }
            None if !body.is_empty() && body.chars().all(|c| c.is_ascii_digit()) => {
                body.parse().ok()
            }
            _ => None,
        };
        let c = code
            .and_then(char::from_u32)
            .filter(|&c| is_xml_char(c))
            .ok_or(Failure::NotXml)?;
        out.push(c);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

fn split_qname(name: &str) -> Scan<(Option<&str>, &str)> {
    match name.split_once(':') {
        None => Ok((None, name)),
        Some((p, l)) if !p.is_empty() && !l.is_empty() && !l.contains(':') => {
            if !l.chars().next().is_some_and(is_name_start) {
                return Err(Failure::NotXml);
            }
            Ok((Some(p), l))
        }
        _ => Err(Failure::NotXml),
    }
}

/// Namespace processing for the root: its own `xmlns` declarations are the
/// only ones in scope.
fn resolve_namespace(element: &str, attributes: &[(String, String)]) -> Scan<QName> {
    let mut default_ns = String::new();
    let mut prefixes: Vec<(&str, &str)> = vec![("xml", XML_NS)];
    for (name, value) in attributes {
        let value = value.as_str();
        if name == "xmlns" {
            if value == XML_NS || value == XMLNS_NS {
                return Err(Failure::NotXml);
            }
            default_ns = value.to_string();
        } else if let Some(prefix) = name.strip_prefix("xmlns:") {
            split_qname(name)?;
            let reserved = prefix == "xmlns" || (prefix == "xml") != (value == XML_NS);
            if value.is_empty() || reserved || value == XMLNS_NS {
                return Err(Failure::NotXml);
            }
            prefixes.push((prefix, value));
        }
    }
    let lookup = |p: &str| {
        prefixes
            .iter()
            .rev()
            .find(|(q, _)| *q == p)
            .map(|(_, v)| *v)
    };
    for (name, _) in attributes {
        if name == "xmlns" || name.starts_with("xmlns:") {
            continue;
        }
        if let (Some(p), _) = split_qname(name)?
            && lookup(p).is_none()
        {
            return Err(Failure::NotXml);
        }
    }
    let (prefix, local) = split_qname(element)?;
    let uri = match prefix {
        None => default_ns,
        Some("xmlns") => return Err(Failure::NotXml),
        Some(p) => lookup(p).ok_or(Failure::NotXml)?.to_string(),
    };
    Ok(QName::new(&uri, local))
}

/// Parses up to the root start tag.
fn scan(data: &[u8]) -> Scan<QName> {
    let decoded = decode(data)?;
    let mut s = Scanner {
        text: decoded.text,
        pos: 0,
        malformed: decoded.malformed,
        entities: Vec::new(),
        external_subset: false,
    };
    if s.at_or_end("<?xml").unwrap_or(false) && s.text.get(5).is_some_and(|&c| is_space(c)) {
        s.xml_decl()?;
    }
    let mut seen_doctype = false;
    loop {
        s.skip_space()?;
        if s.at_or_end("<!--")? {
            s.comment()?;
        } else if s.at_or_end("<?")? {
            s.pi()?;
        } else if s.at_or_end("<!DOCTYPE")? {
            if seen_doctype {
                return Err(Failure::NotXml);
            }
            seen_doctype = true;
            s.doctype()?;
        } else if s.at_or_end("<")? {
            return s.root();
        } else {
            // text in the prolog, or an illegal character
            return Err(Failure::NotXml);
        }
    }
}
