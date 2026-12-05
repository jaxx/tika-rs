// SPDX-License-Identifier: Apache-2.0

//! The JDK's built-in SAX parser (Xerces) as Tika gets it from
//! `XMLReaderUtils.getSAXParserFactory()`: namespace-aware, not
//! validating, `FEATURE_SECURE_PROCESSING` on (commons-secure-xml's
//! `SecureSAXParserFactory.newNSInstance()`), the JDK 21 limits.
//!
//! What the handler sees follows Xerces:
//!
//! - encoding: BOM or `<?xm` autodetection, then the declared encoding
//!   (Xerces' own strict UTF-8 and US-ASCII readers, which fail on a bad
//!   byte; JDK decoders for the rest); line ends normalized to `\n`;
//! - the DOCTYPE's internal subset is read: general and parameter
//!   entities (first declaration wins), attribute defaults and types from
//!   `ATTLIST`, element-only content from `ELEMENT` (whitespace there is
//!   `ignorableWhitespace`); external parts (the external subset, external
//!   entities) are asked of the [`EntityResolver`], and an empty answer
//!   expands to nothing;
//! - namespaces: `startPrefixMapping`/`endPrefixMapping` around each
//!   element, `xmlns` attributes not reported;
//! - comments are dropped (no `LexicalHandler`), CDATA is `characters`,
//!   processing instructions (in the DTD too) go to the handler;
//! - an undeclared entity is fatal, unless an external subset or
//!   parameter entity was referenced and the document is not standalone:
//!   then it is a `skippedEntity`;
//! - secure processing: more than 64000 entity expansions, or entities
//!   adding up to more than 50,000,000 characters, are fatal;
//! - well-formedness errors are fatal `SAXParseException`s with Xerces'
//!   messages; `endDocument` only follows a complete parse.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use encoding_rs::{UTF_16BE, UTF_16LE};

use crate::error::{JavaIoException, TikaError};
use crate::java::nio::charset::Charset;
use crate::java::nio::decoder::CharsetDecoder;
use crate::sax::{Attributes, ContentHandler, EntityResolver, SaxResult};

pub const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";
pub const XMLNS_NS: &str = "http://www.w3.org/2000/xmlns/";

/// `jdk.xml.entityExpansionLimit` under secure processing.
pub const ENTITY_EXPANSION_LIMIT: u64 = 64_000;
/// `jdk.xml.totalEntitySizeLimit` under secure processing.
pub const TOTAL_ENTITY_SIZE_LIMIT: u64 = 50_000_000;

/// XML 1.0 `Char`.
pub(crate) fn is_xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..)
}

pub(crate) fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

/// XML 1.0 (5th edition) `NameStartChar`.
pub(crate) fn is_name_start(c: char) -> bool {
    matches!(c,
        ':' | 'A'..='Z' | '_' | 'a'..='z' | '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}'
        | '\u{F8}'..='\u{2FF}' | '\u{370}'..='\u{37D}' | '\u{37F}'..='\u{1FFF}'
        | '\u{200C}'..='\u{200D}' | '\u{2070}'..='\u{218F}' | '\u{2C00}'..='\u{2FEF}'
        | '\u{3001}'..='\u{D7FF}' | '\u{F900}'..='\u{FDCF}' | '\u{FDF0}'..='\u{FFFD}'
        | '\u{10000}'..='\u{EFFFF}')
}

fn is_ncname_start(c: char) -> bool {
    c != ':' && is_name_start(c)
}

pub(crate) fn is_name_char(c: char) -> bool {
    is_name_start(c)
        || matches!(c, '-' | '.' | '0'..='9' | '\u{B7}' | '\u{300}'..='\u{36F}' | '\u{203F}'..='\u{2040}')
}

/// Parses `data` as a document, sending its events to `handler` and
/// asking `resolver` for external entities and the external DTD subset.
/// Handler errors pass through unchanged; well-formedness errors are
/// [`TikaError::SaxParse`].
pub fn parse(
    data: &[u8],
    handler: &mut dyn ContentHandler,
    resolver: &mut dyn EntityResolver,
) -> SaxResult {
    let mut parser = Parser {
        handler,
        resolver,
        dtd: Dtd::default(),
        standalone: false,
        has_external_dtd: false,
        bindings: Vec::new(),
        elements: Vec::new(),
        text: String::new(),
        entity_ends: Vec::new(),
        expansions: 0,
        entity_size: 0,
        entity_path: Vec::new(),
    };
    parser.handler.start_document()?;
    let decoded = match decode(data) {
        Ok(d) => d,
        Err(DecodeError::Sax(message)) => return Err(parse_error(1, 1, message)),
        // Xerces lets the JDK's `UnsupportedEncodingException` through
        Err(DecodeError::Unsupported(name)) => {
            return Err(JavaIoException {
                class_name: "java.io.UnsupportedEncodingException",
                message: name,
            }
            .into_error());
        }
    };
    let xml11 = decoded.text.starts_with("<?xml")
        && declared_version(&decoded.text).as_deref() == Some("1.1");
    let mut s = Scanner::new(normalize_newlines(&decoded.text, xml11), decoded.malformed);
    // UTF-8 (`UTF8Reader`'s messages): an ASCII reader starts afresh after
    // the declaration
    if s.malformed
        .as_deref()
        .is_some_and(|m| m.starts_with("Invalid byte"))
    {
        s.breaks = buffer_breaks(&s.text);
    }
    parser.document(&mut s)?;
    parser.handler.end_document()
}

fn parse_error(line: usize, column: usize, message: impl Into<String>) -> TikaError {
    TikaError::SaxParse {
        line: line as i32,
        column: column as i32,
        message: message.into(),
    }
}

// ---------------------------------------------------------------------
// decoding

struct Decoded {
    text: String,
    /// Xerces' `MalformedByteSequenceException` message, when decoding
    /// stopped at a bad byte.
    malformed: Option<String>,
}

/// Xerces' `UTF8Reader`: stops at the first bad sequence.
fn decode_utf8(bytes: &[u8]) -> Decoded {
    match std::str::from_utf8(bytes) {
        Ok(s) => Decoded {
            text: s.to_string(),
            malformed: None,
        },
        Err(e) => {
            let valid = e.valid_up_to();
            let text = std::str::from_utf8(&bytes[..valid]).unwrap().to_string();
            let rest = &bytes[valid..];
            let lead = rest[0];
            let len = match lead {
                0xC0..=0xDF => 2,
                0xE0..=0xEF => 3,
                0xF0..=0xF7 => 4,
                _ => 1,
            };
            let message = match e.error_len() {
                _ if len == 1 => "Invalid byte 1 of 1-byte UTF-8 sequence.".to_string(),
                // the sequence runs into the end of the input
                None => format!(
                    "Invalid byte {} of {len}-byte UTF-8 sequence.",
                    rest.len() + 1
                ),
                Some(bad) => {
                    format!(
                        "Invalid byte {} of {len}-byte UTF-8 sequence.",
                        (bad + 1).min(len)
                    )
                }
            };
            Decoded {
                text,
                malformed: Some(message),
            }
        }
    }
}

/// Where Xerces' entity scanner loads its buffer, as positions in `text`:
/// after 64 characters, then 8160 more, then (assumed) 8192 at a time. A
/// load ends a read of character data, which decides what a read error at
/// undecodable bytes loses.
fn buffer_breaks(text: &str) -> Vec<usize> {
    let mut breaks = Vec::new();
    let mut next = 64;
    let mut step = 8160;
    for (count, (at, _)) in text.char_indices().enumerate() {
        if count == next {
            breaks.push(at);
            next += step;
            step = 8192;
        }
    }
    breaks
}

const ASCII_READ_SIZE: usize = 8192;

/// Xerces' `ASCIIReader`: fails at the first byte over 0x7F, losing the
/// whole read that held it. Reads start after the XML declaration (the
/// scanner switches readers there) and are 8192 bytes long.
fn decode_ascii(bytes: &[u8], decl_end: usize) -> Decoded {
    let bad = bytes.iter().position(|&b| b >= 0x80);
    let end = bad.map(|i| {
        if i < decl_end {
            i
        } else {
            decl_end + (i - decl_end) / ASCII_READ_SIZE * ASCII_READ_SIZE
        }
    });
    Decoded {
        text: bytes[..end.unwrap_or(bytes.len())]
            .iter()
            .map(|&b| char::from(b))
            .collect(),
        malformed: bad.map(|i| {
            format!(
                "Byte \"{}\" is not a member of the (7-bit) ASCII character set.",
                bytes[i]
            )
        }),
    }
}

fn decode_lossy(encoding: &'static encoding_rs::Encoding, bytes: &[u8]) -> Decoded {
    let (s, _) = encoding.decode_without_bom_handling(bytes);
    Decoded {
        text: s.into_owned(),
        malformed: None,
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
/// `Err` for UCS-4 and EBCDIC, which are not supported here.
fn autodetect(data: &[u8]) -> Result<(Family, usize), String> {
    let b = |i: usize| data.get(i).copied();
    match (b(0), b(1), b(2), b(3)) {
        (Some(0xEF), Some(0xBB), Some(0xBF), _) => Ok((Family::Ascii, 3)),
        (Some(0x00), Some(0x00), Some(0xFE), Some(0xFF))
        | (Some(0xFF), Some(0xFE), Some(0x00), Some(0x00))
        | (Some(0x00), Some(0x00), Some(0x00), Some(0x3C))
        | (Some(0x3C), Some(0x00), Some(0x00), Some(0x00)) => {
            Err("The encoding \"ISO-10646-UCS-4\" is not supported.".to_string())
        }
        (Some(0x4C), Some(0x6F), Some(0xA7), Some(0x94)) => {
            Err("The encoding \"CP037\" is not supported.".to_string())
        }
        (Some(0xFE), Some(0xFF), _, _) => Ok((Family::Utf16Be, 2)),
        (Some(0xFF), Some(0xFE), _, _) => Ok((Family::Utf16Le, 2)),
        (Some(0x00), Some(0x3C), Some(0x00), Some(0x3F)) => Ok((Family::Utf16Be, 0)),
        (Some(0x3C), Some(0x00), Some(0x3F), Some(0x00)) => Ok((Family::Utf16Le, 0)),
        _ => Ok((Family::Ascii, 0)),
    }
}

/// The `encoding` pseudo-attribute of a leading XML declaration (or text
/// declaration), read from ASCII-compatible bytes.
fn declared_encoding(bytes: &[u8]) -> Option<String> {
    let head = &bytes[..bytes.len().min(1024)];
    if !head.starts_with(b"<?xml") || !head.get(5).is_some_and(|&b| is_space(char::from(b))) {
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

fn valid_encoding_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// Why a document cannot be decoded.
enum DecodeError {
    /// A fatal error, reported at the start.
    Sax(String),
    /// A declared encoding Java does not know (`UnsupportedEncodingException`).
    Unsupported(String),
}

fn decode(data: &[u8]) -> Result<Decoded, DecodeError> {
    let (family, bom) = autodetect(data).map_err(DecodeError::Sax)?;
    let bytes = &data[bom..];
    match family {
        Family::Utf16Be => Ok(decode_lossy(UTF_16BE, bytes)),
        Family::Utf16Le => Ok(decode_lossy(UTF_16LE, bytes)),
        Family::Ascii => {
            let Some(label) = declared_encoding(bytes) else {
                return Ok(decode_utf8(bytes));
            };
            if !valid_encoding_name(&label) {
                // the declaration's own syntax check reports it
                return Ok(decode_utf8(bytes));
            }
            match label.to_ascii_uppercase().as_str() {
                "UTF-8" | "UTF8" => return Ok(decode_utf8(bytes)),
                "US-ASCII" | "ASCII" => {
                    let decl_end = bytes
                        .windows(2)
                        .position(|w| w == b"?>")
                        .map_or(0, |i| i + 2);
                    return Ok(decode_ascii(bytes, decl_end));
                }
                "UTF-16" | "UTF-16BE" | "UTF-16LE" => {
                    // declared over 8-bit bytes: Xerces reads on past the
                    // declaration as UTF-16 (big-endian unless named LE)
                    let decl_end = bytes
                        .windows(2)
                        .position(|w| w == b"?>")
                        .map_or(0, |i| i + 2);
                    let encoding = if label.eq_ignore_ascii_case("UTF-16LE") {
                        UTF_16LE
                    } else {
                        UTF_16BE
                    };
                    let mut text: String =
                        bytes[..decl_end].iter().map(|&b| char::from(b)).collect();
                    text.push_str(&decode_lossy(encoding, &bytes[decl_end..]).text);
                    return Ok(Decoded {
                        text,
                        malformed: None,
                    });
                }
                "UTF-32" | "UTF-32BE" | "UTF-32LE" | "ISO-10646-UCS-2" | "ISO-10646-UCS-4" => {
                    // a 16- or 32-bit encoding declared over 8-bit bytes
                    // (not checked against Java)
                    return Err(DecodeError::Sax(format!(
                        "Encoding \"{label}\" does not match the autodetected encoding."
                    )));
                }
                _ => {}
            }
            let decoder = Charset::for_name(&label)
                .ok()
                .and_then(CharsetDecoder::new)
                .ok_or(DecodeError::Unsupported(label))?;
            let mut decoder = decoder;
            let mut text = String::with_capacity(bytes.len());
            decoder.decode(bytes, true, &mut text);
            Ok(Decoded {
                text,
                malformed: None,
            })
        }
    }
}

/// The `version` of a leading XML declaration.
fn declared_version(text: &str) -> Option<String> {
    let decl = &text[..text.find("?>")?];
    let rest = decl[decl.find("version")? + "version".len()..].trim_start();
    let rest = rest.strip_prefix('=')?.trim_start();
    let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let rest = &rest[1..];
    Some(rest[..rest.find(quote)?].to_string())
}

/// `\r\n` and lone `\r` become `\n`, as Xerces' entity scanner reads them;
/// in XML 1.1 also NEL, `\r` NEL and U+2028.
fn normalize_newlines(text: &str, xml11: bool) -> String {
    let special = |c: char| c == '\r' || (xml11 && (c == '\u{85}' || c == '\u{2028}'));
    if !text.contains(special) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if special(c) {
            let pair = chars.peek() == Some(&'\n') || (xml11 && chars.peek() == Some(&'\u{85}'));
            if c == '\r' && pair {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(c);
        }
    }
    out
}

// ---------------------------------------------------------------------
// the scanner

/// A run of text being parsed: the document, or an entity's replacement
/// text.
struct Scanner {
    text: String,
    pos: usize,
    /// The document ends at bytes the encoding cannot decode.
    malformed: Option<String>,
    /// The last computed location: position, line, start of that line.
    /// Positions only grow, so locating is linear over a parse.
    located: Cell<(usize, usize, usize)>,
    /// Where Xerces' buffer loads split the text (see `buffer_breaks`).
    breaks: Vec<usize>,
}

impl Scanner {
    fn new(text: String, malformed: Option<String>) -> Self {
        Scanner {
            text,
            pos: 0,
            malformed,
            located: Cell::new((0, 1, 0)),
            breaks: Vec::new(),
        }
    }

    /// An entity's replacement text: errors in it are located in it, as
    /// Xerces does.
    fn entity(text: String) -> Self {
        Scanner::new(text, None)
    }

    /// The 1-based line and column of the current position.
    fn location(&self) -> (usize, usize) {
        let (mut from, mut line, mut line_start) = self.located.get();
        if from > self.pos {
            (from, line, line_start) = (0, 1, 0);
        }
        for (i, b) in self.text.as_bytes()[from..self.pos].iter().enumerate() {
            if *b == b'\n' {
                line += 1;
                line_start = from + i + 1;
            }
        }
        self.located.set((self.pos, line, line_start));
        let column = self.text[line_start..self.pos].chars().count() + 1;
        (line, column)
    }

    fn error(&self, message: impl Into<String>) -> TikaError {
        let (line, column) = self.location();
        parse_error(line, column, message)
    }

    /// The end of the text: the undecodable bytes' error, or `eof`.
    fn end_error(&self, eof: &str) -> TikaError {
        match &self.malformed {
            Some(m) => self.error(m.clone()),
            None => self.error(eof),
        }
    }

    fn peek(&self) -> Option<char> {
        self.text[self.pos..].chars().next()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.text[self.pos..].chars().nth(offset)
    }

    fn at(&self, s: &str) -> bool {
        self.text[self.pos..].starts_with(s)
    }

    fn eof(&self) -> bool {
        self.pos >= self.text.len()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn skip(&mut self, s: &str) {
        debug_assert!(self.at(s));
        self.pos += s.len();
    }

    /// `S?`; whether any space was skipped.
    fn skip_space(&mut self) -> bool {
        let start = self.pos;
        while self.peek().is_some_and(is_space) {
            self.pos += 1;
        }
        self.pos > start
    }

    /// A `Name`, or `None` (nothing consumed) when none starts here.
    fn name(&mut self) -> Option<String> {
        let first = self.peek().filter(|&c| is_name_start(c))?;
        let start = self.pos;
        self.pos += first.len_utf8();
        while let Some(c) = self.peek().filter(|&c| is_name_char(c)) {
            self.pos += c.len_utf8();
        }
        Some(self.text[start..self.pos].to_string())
    }

    /// A `QName` as Xerces' namespace scanner reads one: an NCName, then
    /// `:` and an NCName if one follows; `None` when no NCName starts here.
    fn qname(&mut self) -> Option<String> {
        let start = self.pos;
        self.ncname()?;
        if self.at(":") && self.peek_at(1).is_some_and(is_ncname_start) {
            self.pos += 1;
            self.ncname();
        }
        Some(self.text[start..self.pos].to_string())
    }

    fn ncname(&mut self) -> Option<()> {
        let first = self.peek().filter(|&c| is_ncname_start(c))?;
        self.pos += first.len_utf8();
        while let Some(c) = self.peek().filter(|&c| c != ':' && is_name_char(c)) {
            self.pos += c.len_utf8();
        }
        Some(())
    }

    /// An `Nmtoken`.
    fn nmtoken(&mut self) -> Option<String> {
        let start = self.pos;
        while let Some(c) = self.peek().filter(|&c| is_name_char(c)) {
            self.pos += c.len_utf8();
        }
        (self.pos > start).then(|| self.text[start..self.pos].to_string())
    }
}

// ---------------------------------------------------------------------
// the DTD

#[derive(Debug, Clone)]
enum EntityDef {
    Internal(String),
    External {
        public_id: Option<String>,
        system_id: String,
        /// `NDATA`: an unparsed entity
        unparsed: bool,
    },
}

#[derive(Debug, Clone)]
struct AttDecl {
    name: String,
    type_: String,
    /// The default (or `#FIXED`) value, normalized.
    default: Option<String>,
}

#[derive(Debug, Default)]
struct Dtd {
    general: HashMap<String, EntityDef>,
    parameter: HashMap<String, EntityDef>,
    attlists: HashMap<String, Vec<AttDecl>>,
    /// Elements declared with element-only (children) content.
    element_only: HashSet<String>,
}

// ---------------------------------------------------------------------
// the parser

struct OpenElement {
    q_name: String,
    uri: String,
    local: String,
    /// Prefixes this element declared, in order.
    prefixes: Vec<String>,
    element_only: bool,
    /// The entity nesting level the element started at.
    entity_level: usize,
}

/// Where an invalid character was found, for its message.
#[derive(Clone, Copy)]
enum CharContext {
    Content,
    Prolog,
    Misc,
    Comment,
    Pi,
    Cdata,
    Dtd,
}

fn invalid_char_message(context: CharContext, c: char) -> String {
    let code = format!("{:x}", c as u32);
    match context {
        CharContext::Content => format!(
            "An invalid XML character (Unicode: 0x{code}) was found in the element content of \
             the document."
        ),
        CharContext::Prolog => {
            format!(
                "An invalid XML character (Unicode: 0x{code}) was found in the prolog of the document."
            )
        }
        CharContext::Misc => format!(
            "An invalid XML character (Unicode: 0x{code}) was found in markup after the end of \
             the element content."
        ),
        CharContext::Comment => {
            format!("An invalid XML character (Unicode: 0x{code}) was found in the comment.")
        }
        CharContext::Pi => format!(
            "An invalid XML character (Unicode: 0x{code}) was found in the processing \
             instruction."
        ),
        CharContext::Cdata => {
            format!("An invalid XML character (Unicode: 0x{code}) was found in the CDATA section.")
        }
        CharContext::Dtd => format!(
            "An invalid XML character (Unicode: 0x{code}) was found in the markup after the \
             start of the document type declaration."
        ),
    }
}

const EOF_IN_ENTITY: &str = "XML document structures must start and end within the same entity.";
const PREMATURE_EOF: &str = "Premature end of file.";
const DTD_MARKUP: &str = "The markup declarations contained or pointed to by the document type \
                          declaration must be well-formed.";

struct Parser<'a> {
    handler: &'a mut dyn ContentHandler,
    resolver: &'a mut dyn EntityResolver,
    dtd: Dtd,
    standalone: bool,
    /// An external subset or parameter entity was referenced
    /// (`fHasExternalDTD`/`fHasPEReferences`): undeclared entities are
    /// skipped, not fatal.
    has_external_dtd: bool,
    /// In-scope namespace bindings, innermost last.
    bindings: Vec<(String, String)>,
    elements: Vec<OpenElement>,
    /// Characters not yet reported.
    text: String,
    /// Where entities ended inside `text`.
    entity_ends: Vec<usize>,
    expansions: u64,
    entity_size: u64,
    /// The general entities being expanded, outermost first.
    entity_path: Vec<String>,
}

type Res<T> = Result<T, TikaError>;

impl Parser<'_> {
    // ----- document structure -----

    fn document(&mut self, s: &mut Scanner) -> SaxResult {
        if s.at("<?xml") && s.peek_at(5).is_some_and(is_space) {
            self.xml_decl(s)?;
        }
        let mut seen_doctype = false;
        loop {
            s.skip_space();
            if s.eof() {
                return Err(s.end_error(PREMATURE_EOF));
            }
            if s.at("<!--") {
                self.comment(s)?;
            } else if s.at("<?") {
                self.pi(s)?;
            } else if s.at("<!DOCTYPE") {
                if seen_doctype {
                    s.skip("<!DOCTYPE");
                    return Err(s.error("Already seen doctype."));
                }
                seen_doctype = true;
                self.doctype(s)?;
            } else if s.at("<!") {
                s.skip("<!");
                return Err(s.error("Comment must start with \"<!--\"."));
            } else if s.at("<") {
                if !s.peek_at(1).is_some_and(is_ncname_start) {
                    return Err(s.error(
                        "The markup in the document preceding the root element must be \
                         well-formed.",
                    ));
                }
                break;
            } else {
                let c = s.peek().unwrap();
                if !is_xml_char(c) {
                    return Err(s.error(invalid_char_message(CharContext::Prolog, c)));
                }
                return Err(s.error("Content is not allowed in prolog."));
            }
        }
        self.start_tag(s)?;
        self.content(s, 0, true)?;
        // the epilog
        loop {
            s.skip_space();
            if s.eof() {
                if s.malformed.is_some() {
                    return Err(s.end_error(""));
                }
                return Ok(());
            }
            if s.at("<!--") {
                self.comment(s)?;
            } else if s.at("<?") {
                self.pi(s)?;
            } else if s.at("<!") {
                s.skip("<!");
                return Err(s.error("Comment must start with \"<!--\"."));
            } else if s.at("<") {
                s.skip("<");
                return Err(s.error(
                    "The markup in the document following the root element must be \
                     well-formed.",
                ));
            } else {
                let c = s.peek().unwrap();
                if !is_xml_char(c) {
                    return Err(s.error(invalid_char_message(CharContext::Misc, c)));
                }
                return Err(s.error("Content is not allowed in trailing section."));
            }
        }
    }

    /// `<?xml` VersionInfo EncodingDecl? SDDecl? S? `?>`.
    fn xml_decl(&mut self, s: &mut Scanner) -> SaxResult {
        s.skip("<?xml");
        s.skip_space();
        let mut seen_version = false;
        let mut seen_encoding = false;
        loop {
            if s.at("?>") {
                s.skip("?>");
                break;
            }
            let Some(name) = s.name() else {
                return Err(s.end_or("The XML declaration must end with \"?>\"."));
            };
            s.skip_space();
            if s.bump() != Some('=') {
                return Err(s.error(format!(
                    "The ' = ' character must follow \"{name}\" in the XML declaration."
                )));
            }
            s.skip_space();
            let value = self.quoted(
                s,
                &format!(
                    "The value following \"{name}\" in the XML declaration must be a quoted string."
                ),
            )?;
            match name.as_str() {
                "version" if !seen_version && !seen_encoding => {
                    if value != "1.0" && value != "1.1" {
                        return Err(s.error(format!(
                            "XML version \"{value}\" is not supported, only XML 1.0 is supported."
                        )));
                    }
                    seen_version = true;
                }
                "encoding" if seen_version && !seen_encoding => {
                    if !valid_encoding_name(&value) {
                        return Err(s.error(format!("Invalid encoding name \"{value}\".")));
                    }
                    seen_encoding = true;
                }
                "standalone" if seen_version => {
                    if value != "yes" && value != "no" {
                        return Err(s.error(format!(
                            "The standalone document declaration value must be \"yes\" or \
                             \"no\", not \"{value}\"."
                        )));
                    }
                    self.standalone = value == "yes";
                }
                "version" => {
                    return Err(s.error("The version is required in the XML declaration."));
                }
                _ => {
                    return Err(s.error("The XML declaration must end with \"?>\"."));
                }
            }
            if !s.skip_space() && !s.at("?>") {
                return Err(s.error("The XML declaration must end with \"?>\"."));
            }
        }
        if !seen_version {
            return Err(s.error("The version is required in the XML declaration."));
        }
        Ok(())
    }

    /// A quoted literal, unexpanded.
    fn quoted(&mut self, s: &mut Scanner, missing: &str) -> Res<String> {
        let quote = match s.peek() {
            Some(q @ ('"' | '\'')) => q,
            _ => return Err(s.error(missing)),
        };
        s.bump();
        let start = s.pos;
        loop {
            match s.bump() {
                None => return Err(s.end_error(PREMATURE_EOF)),
                Some(c) if c == quote => return Ok(s.text[start..s.pos - 1].to_string()),
                Some(c) if !is_xml_char(c) => {
                    return Err(s.error(invalid_char_message(CharContext::Dtd, c)));
                }
                Some(_) => {}
            }
        }
    }

    /// `<!--` ... `-->`: checked and dropped.
    fn comment(&mut self, s: &mut Scanner) -> SaxResult {
        s.skip("<!--");
        loop {
            if s.at("--") {
                s.skip("--");
                if s.at(">") {
                    s.skip(">");
                    return Ok(());
                }
                if s.eof() {
                    return Err(s.end_error("The comment must end with \"-->\"."));
                }
                return Err(s.error("The string \"--\" is not permitted within comments."));
            }
            match s.bump() {
                None => return Err(s.end_error("The comment must end with \"-->\".")),
                Some(c) if !is_xml_char(c) => {
                    return Err(s.error(invalid_char_message(CharContext::Comment, c)));
                }
                Some(_) => {}
            }
        }
    }

    /// `<?target data?>`, reported to the handler.
    fn pi(&mut self, s: &mut Scanner) -> SaxResult {
        self.pi_inner(s, true)
    }

    /// A processing instruction checked but not reported.
    fn pi_unreported(&mut self, s: &mut Scanner) -> SaxResult {
        self.pi_inner(s, false)
    }

    fn pi_inner(&mut self, s: &mut Scanner, report: bool) -> SaxResult {
        s.skip("<?");
        let Some(target) = s.name() else {
            return Err(
                s.error("The processing instruction must begin with the name of the target.")
            );
        };
        if target.eq_ignore_ascii_case("xml") {
            return Err(s.error(
                "The processing instruction target matching \"[xX][mM][lL]\" is not allowed.",
            ));
        }
        let data = if s.at("?>") {
            s.skip("?>");
            String::new()
        } else {
            if !s.skip_space() {
                if s.eof() {
                    return Err(s.end_error("The processing instruction must end with \"?>\"."));
                }
                return Err(s.error(
                    "White space is required between the processing instruction target and data.",
                ));
            }
            let start = s.pos;
            loop {
                if s.at("?>") {
                    let data = s.text[start..s.pos].to_string();
                    s.skip("?>");
                    break data;
                }
                match s.bump() {
                    None => {
                        return Err(s.end_error("The processing instruction must end with \"?>\"."));
                    }
                    Some(c) if !is_xml_char(c) => {
                        return Err(s.error(invalid_char_message(CharContext::Pi, c)));
                    }
                    Some(_) => {}
                }
            }
        };
        if !report {
            return Ok(());
        }
        self.flush()?;
        self.handler.processing_instruction(&target, &data)
    }

    // ----- content -----

    /// Element content until the element open at `base` closes (the
    /// document) or the text ends (an entity, which must close what it
    /// opened).
    fn content(&mut self, s: &mut Scanner, base: usize, document: bool) -> SaxResult {
        let level = self.entity_path.len();
        loop {
            if document && self.elements.len() == base {
                return Ok(());
            }
            let Some(c) = s.peek() else {
                if document {
                    // as at a bad character: whole calls (two reads) only
                    let chunks = self.chunk_starts().len();
                    self.flush_chunks(chunks - chunks % 2)?;
                    return Err(s.end_error(EOF_IN_ENTITY));
                }
                // the text runs on past the entity's end: not reported yet,
                // but Xerces' read of it ends here
                if self.elements.len() != base {
                    return Err(s.error(EOF_IN_ENTITY));
                }
                self.entity_ends.push(self.text.len());
                return Ok(());
            };
            match c {
                '<' => {
                    if s.at("</") {
                        self.end_tag(s, level)?;
                    } else if s.at("<!--") {
                        self.flush()?;
                        self.comment(s)?;
                    } else if s.at("<![CDATA[") {
                        self.cdata(s)?;
                    } else if s.at("<?") {
                        self.pi(s)?;
                    } else if s.peek_at(1).is_some_and(is_ncname_start) {
                        self.start_tag(s)?;
                    } else {
                        return Err(s.error(
                            "The content of elements must consist of well-formed character data \
                             or markup.",
                        ));
                    }
                }
                '&' => self.content_reference(s)?,
                ']' if s.at("]]>") => {
                    // the call whose read meets `]]>` is lost
                    let chunks = self.chunk_starts().len();
                    self.flush_chunks(2 * ((chunks - 1) / 2))?;
                    s.skip("]]>");
                    return Err(s.error(
                        "The character sequence \"]]>\" must not appear in content unless used \
                         to mark the end of a CDATA section.",
                    ));
                }
                ']' => {
                    s.bump();
                    self.text.push(']');
                }
                _ => {
                    // a run of character data, up to the next buffer load
                    if s.breaks.binary_search(&s.pos).is_ok() {
                        self.entity_ends.push(self.text.len());
                    }
                    let rest = &s.text[s.pos..];
                    let mut end = rest.find(['<', '&', ']']).unwrap_or(rest.len());
                    if let Some(&b) = s.breaks.iter().find(|&&b| b > s.pos) {
                        end = end.min(b - s.pos);
                    }
                    let run = &rest[..end];
                    if let Some((at, bad)) = run.char_indices().find(|&(_, c)| !is_xml_char(c)) {
                        // a read stopping at the bad character as the
                        // second of its call is reported; as the first, lost
                        self.text.push_str(&run[..at]);
                        s.pos += at;
                        let chunks = self.chunk_starts().len();
                        self.flush_chunks(chunks - chunks % 2)?;
                        return Err(s.error(invalid_char_message(CharContext::Content, bad)));
                    }
                    self.text.push_str(run);
                    s.pos += end;
                }
            }
        }
    }

    /// Where the pending text's reads start, as Xerces reads character
    /// data: one read takes leading line ends, then characters up to a
    /// line end, a `]` run (included) or the end of an entity. A SAX
    /// `characters` call holds up to two reads, so a fatal error part-way
    /// loses some of the text before it.
    fn chunk_starts(&self) -> Vec<usize> {
        let bytes = self.text.as_bytes();
        let mut starts = vec![0];
        for i in 1..=bytes.len() {
            let after_brackets = bytes[i - 1] == b']' && bytes.get(i) != Some(&b']');
            let line_end = bytes.get(i) == Some(&b'\n') && !matches!(bytes[i - 1], b'\n' | b']');
            if after_brackets || line_end {
                starts.push(i);
            }
        }
        for &end in &self.entity_ends {
            starts.push(end);
        }
        starts.sort_unstable();
        starts.dedup_by(|a, b| a == b && *a != 0);
        // an entity ending at the very start still opens a read of its own
        if self.entity_ends.first() == Some(&0) {
            starts.insert(0, 0);
        }
        starts
    }

    /// Reports the first `n` reads of the pending text and drops the rest
    /// (a fatal error follows).
    fn flush_chunks(&mut self, n: usize) -> SaxResult {
        let starts = self.chunk_starts();
        if n < starts.len() {
            self.text.truncate(starts[n]);
        }
        self.flush()?;
        self.text.clear();
        Ok(())
    }

    /// Reports pending characters: ignorable whitespace in element-only
    /// content, else characters.
    fn flush(&mut self) -> SaxResult {
        if self.text.is_empty() {
            self.entity_ends.clear();
            return Ok(());
        }
        let element_only = self.elements.last().is_some_and(|e| e.element_only);
        if !element_only {
            self.entity_ends.clear();
            let text = std::mem::take(&mut self.text);
            return self.handler.characters(&text);
        }
        // Xerces tells whitespace from text per call: two reads at a time
        let starts = self.chunk_starts();
        self.entity_ends.clear();
        let text = std::mem::take(&mut self.text);
        let mut bounds: Vec<usize> = starts.iter().copied().step_by(2).collect();
        bounds.push(text.len());
        for w in bounds.windows(2) {
            let call = &text[w[0]..w[1]];
            if call.is_empty() {
                continue;
            }
            if call.chars().all(is_space) {
                self.handler.ignorable_whitespace(call)?;
            } else {
                self.handler.characters(call)?;
            }
        }
        Ok(())
    }

    fn cdata(&mut self, s: &mut Scanner) -> SaxResult {
        s.skip("<![CDATA[");
        self.flush()?;
        let start = s.pos;
        loop {
            if s.at("]]>") {
                let text = s.text[start..s.pos].to_string();
                s.skip("]]>");
                if !text.is_empty() {
                    self.handler.characters(&text)?;
                }
                return Ok(());
            }
            match s.bump() {
                None => return Err(s.end_error(EOF_IN_ENTITY)),
                Some(c) if !is_xml_char(c) => {
                    return Err(s.error(invalid_char_message(CharContext::Cdata, c)));
                }
                Some(_) => {}
            }
        }
    }

    /// `&#...;` (the `&#` matched): the character.
    fn char_ref(&mut self, s: &mut Scanner) -> Res<char> {
        s.skip("&#");
        let hex = s.at("x");
        if hex {
            s.skip("x");
        }
        let start = s.pos;
        while s.peek().is_some_and(|c| {
            if hex {
                c.is_ascii_hexdigit()
            } else {
                c.is_ascii_digit()
            }
        }) {
            s.bump();
        }
        let digits = s.text[start..s.pos].to_string();
        if digits.is_empty() {
            return Err(s.error(if hex {
                "A hexadecimal representation must immediately follow the \"&#x\" in a character \
                 reference."
            } else {
                "A decimal representation must immediately follow the \"&#\" in a character \
                 reference."
            }));
        }
        if !s.at(";") {
            return Err(s.end_or("The character reference must end with the ';' delimiter."));
        }
        s.skip(";");
        let code = if hex {
            u32::from_str_radix(&digits, 16).ok()
        } else {
            digits.parse().ok()
        };
        code.and_then(char::from_u32)
            .filter(|&c| is_xml_char(c))
            .ok_or_else(|| {
                let written = if hex {
                    format!("x{digits}")
                } else {
                    digits.clone()
                };
                s.error(format!(
                    "Character reference \"&#{written}\" is an invalid XML character."
                ))
            })
    }

    /// `&name;` (the `&` matched): the name.
    fn entity_ref_name(&mut self, s: &mut Scanner) -> Res<String> {
        s.skip("&");
        let Some(name) = s.name() else {
            return Err(s.error(
                "The entity name must immediately follow the '&' in the entity reference.",
            ));
        };
        if !s.at(";") {
            return Err(s.end_or(&format!(
                "The reference to entity \"{name}\" must end with the ';' delimiter."
            )));
        }
        s.skip(";");
        Ok(name)
    }

    /// Counts an entity expansion against the secure-processing limits.
    fn count_expansion(&mut self, s: &Scanner, size: usize) -> SaxResult {
        self.expansions += 1;
        if self.expansions > ENTITY_EXPANSION_LIMIT {
            // located at the start of the entity being entered
            return Err(parse_error(
                1,
                1,
                format!(
                    "JAXP00010001: The parser has encountered more than \"{ENTITY_EXPANSION_LIMIT}\" \
                 entity expansions in this document; this is the limit imposed by the JDK."
                ),
            ));
        }
        self.entity_size += size as u64;
        if self.entity_size > TOTAL_ENTITY_SIZE_LIMIT {
            return Err(s.error(format!(
                "JAXP00010004: The accumulated size of entities is \"{}\" that exceeded the \
                 \"{}\" limit set by \"FEATURE_SECURE_PROCESSING\".",
                group_thousands(self.entity_size),
                group_thousands(TOTAL_ENTITY_SIZE_LIMIT)
            )));
        }
        Ok(())
    }

    fn check_recursion(&self, s: &Scanner, name: &str) -> SaxResult {
        if let Some(at) = self.entity_path.iter().position(|n| n == name) {
            // Xerces: the name, the entities opened after the repeated
            // one, the current entity, the name again
            let last = self.entity_path.len() - 1;
            let mut path = vec![name];
            if at < last {
                path.extend(self.entity_path[at + 1..last].iter().map(String::as_str));
            }
            path.push(&self.entity_path[last]);
            path.push(name);
            return Err(s.error(format!(
                "Recursive entity reference \"{name}\". (Reference path: {}),",
                path.join(" -> ")
            )));
        }
        Ok(())
    }

    /// A reference in content.
    fn content_reference(&mut self, s: &mut Scanner) -> SaxResult {
        // the text before a reference is reported; the reference's own
        // character comes in a call of its own
        self.flush()?;
        if s.at("&#") {
            let c = self.char_ref(s)?;
            return self.handler.characters(c.encode_utf8(&mut [0; 4]));
        }
        let name = self.entity_ref_name(s)?;
        if let Some(c) = predefined(&name) {
            return self.handler.characters(c.encode_utf8(&mut [0; 4]));
        }
        let Some(def) = self.dtd.general.get(&name).cloned() else {
            if self.has_external_dtd && !self.standalone {
                self.flush()?;
                return self.handler.skipped_entity(&name);
            }
            return Err(s.error(format!(
                "The entity \"{name}\" was referenced, but not declared."
            )));
        };
        let text = match def {
            EntityDef::Internal(text) => text,
            EntityDef::External { unparsed: true, .. } => {
                return Err(s.error(format!(
                    "The unparsed entity reference \"&{name};\" is not permitted."
                )));
            }
            EntityDef::External {
                public_id,
                system_id,
                ..
            } => {
                let bytes = self.resolve(public_id.as_deref(), &system_id);
                external_text(&bytes)
            }
        };
        self.check_recursion(s, &name)?;
        self.count_expansion(s, text.chars().count())?;
        self.flush()?;
        self.entity_path.push(name);
        let mut entity = Scanner::entity(text);
        let base = self.elements.len();
        self.content(&mut entity, base, false)?;
        self.entity_path.pop();
        Ok(())
    }

    /// Asks the resolver for an external entity. The system id goes as
    /// written: Xerces expands it against the base only after asking.
    fn resolve(&mut self, public_id: Option<&str>, system_id: &str) -> Vec<u8> {
        self.resolver
            .resolve_entity(public_id, Some(system_id))
            .unwrap_or_default()
    }

    // ----- tags -----

    fn start_tag(&mut self, s: &mut Scanner) -> SaxResult {
        self.flush()?;
        s.skip("<");
        let Some(q_name) = s.qname() else {
            return Err(s.error(
                "The content of elements must consist of well-formed character data or markup.",
            ));
        };
        let mut raw: Vec<(String, String, String)> = Vec::new();
        let empty;
        loop {
            let spaced = s.skip_space();
            match s.peek() {
                Some('>') => {
                    s.bump();
                    empty = false;
                    break;
                }
                Some('/') => {
                    s.bump();
                    if s.peek() != Some('>') {
                        return Err(s.end_or(&format!(
                            "Element type \"{q_name}\" must be followed by either attribute \
                             specifications, \">\" or \"/>\"."
                        )));
                    }
                    s.bump();
                    empty = true;
                    break;
                }
                None => return Err(s.end_error(EOF_IN_ENTITY)),
                Some(c) if spaced && is_ncname_start(c) => {
                    let name = s.qname().unwrap();
                    s.skip_space();
                    if s.peek() != Some('=') {
                        return Err(s.end_or(&format!(
                            "Attribute name \"{name}\" associated with an element type \
                             \"{q_name}\" must be followed by the ' = ' character."
                        )));
                    }
                    s.bump();
                    s.skip_space();
                    let value = self.attribute_value(s, &q_name, &name)?;
                    // a namespace declaration is checked as it is read,
                    // repeats included (Xerces adds it by qname at once)
                    let is_ns = name == "xmlns" || name.starts_with("xmlns:");
                    if is_ns && raw.iter().any(|(n, _, _)| *n == name) {
                        return Err(s.error(format!(
                            "Attribute \"{name}\" was already specified for element \"{q_name}\"."
                        )));
                    }
                    if name == "xmlns" {
                        check_binding(s, "", &value)?;
                    } else if let Some(p) = name.strip_prefix("xmlns:") {
                        check_binding(s, p, &value)?;
                    }
                    let type_ = self.declared_type(&q_name, &name);
                    let value = if type_ == "CDATA" {
                        value
                    } else {
                        collapse_spaces(&value)
                    };
                    raw.push((name, value, type_));
                }
                Some(_) => {
                    return Err(s.error(format!(
                        "Element type \"{q_name}\" must be followed by either attribute \
                         specifications, \">\" or \"/>\"."
                    )));
                }
            }
        }
        // attribute defaults from the DTD
        if let Some(decls) = self.dtd.attlists.get(&q_name) {
            for decl in decls {
                if let Some(default) = &decl.default
                    && !raw.iter().any(|(n, _, _)| *n == decl.name)
                {
                    raw.push((decl.name.clone(), default.clone(), decl.type_.clone()));
                }
            }
        }
        // namespaces; the rest of the checks come after the whole tag
        let mut prefixes = Vec::new();
        for (name, value, _) in &raw {
            let prefix = if name == "xmlns" {
                ""
            } else if let Some(p) = name.strip_prefix("xmlns:") {
                p
            } else {
                continue;
            };
            if prefix == "xml" {
                // its binding is fixed, and not reported
                continue;
            }
            if prefixes.iter().any(|p| p == prefix) {
                // a repeated declaration: the duplicate check reports it
                continue;
            }
            check_binding(s, prefix, value)?;
            self.bindings.push((prefix.to_string(), value.clone()));
            prefixes.push(prefix.to_string());
        }
        let (prefix, local) = split_q_name(s, &q_name)?;
        let uri = match prefix {
            None => self.lookup("").unwrap_or_default().to_string(),
            Some("xmlns") => {
                return Err(s.error(format!(
                    "Element \"{q_name}\" cannot have \"xmlns\" as its prefix."
                )));
            }
            Some(p) => match self.lookup(p) {
                Some(uri) => uri.to_string(),
                None => {
                    return Err(s.error(format!(
                        "The prefix \"{p}\" for element \"{q_name}\" is not bound."
                    )));
                }
            },
        };
        let mut atts = Attributes::new();
        for (name, value, type_) in &raw {
            if name == "xmlns" || name.starts_with("xmlns:") {
                continue;
            }
            let (a_prefix, a_local) = split_q_name(s, name)?;
            let a_uri = match a_prefix {
                None => "",
                Some(p) => match self.lookup(p) {
                    Some(u) => u,
                    None => {
                        return Err(s.error(format!(
                            "The prefix \"{p}\" for attribute \"{name}\" associated with an \
                             element type \"{q_name}\" is not bound."
                        )));
                    }
                },
            };
            atts.add_attribute(a_uri, a_local, name, type_, value);
        }
        // duplicates, by namespace and local name
        for i in 1..atts.get_length() {
            let (a_uri, a_local) = (atts.get_uri(i).unwrap(), atts.get_local_name(i).unwrap());
            if atts.get_index_ns(a_uri, a_local) != Some(i) {
                return Err(s.error(if a_uri.is_empty() {
                    format!(
                        "Attribute \"{a_local}\" was already specified for element \"{q_name}\"."
                    )
                } else {
                    format!(
                        "Attribute \"{a_local}\" bound to namespace \"{a_uri}\" was already \
                         specified for element \"{q_name}\"."
                    )
                }));
            }
        }
        // repeated namespace declarations
        for (i, (name, _, _)) in raw.iter().enumerate() {
            if (name == "xmlns" || name.starts_with("xmlns:"))
                && raw[..i].iter().any(|(n, _, _)| n == name)
            {
                return Err(s.error(format!(
                    "Attribute \"{name}\" was already specified for element \"{q_name}\"."
                )));
            }
        }
        let local = local.to_string();
        for p in &prefixes {
            let uri = self.lookup(p).unwrap_or_default().to_string();
            self.handler.start_prefix_mapping(p, &uri)?;
        }
        self.handler.start_element(&uri, &local, &q_name, &atts)?;
        let element = OpenElement {
            element_only: self.dtd.element_only.contains(&q_name),
            q_name,
            uri,
            local,
            prefixes,
            entity_level: self.entity_path.len(),
        };
        if empty {
            self.close(element)
        } else {
            self.elements.push(element);
            Ok(())
        }
    }

    fn end_tag(&mut self, s: &mut Scanner, level: usize) -> SaxResult {
        self.flush()?;
        s.skip("</");
        let Some(open) = self.elements.last() else {
            return Err(s.error(
                "The markup in the document following the root element must be well-formed.",
            ));
        };
        // Xerces' scanEndElement: the expected name is matched as a plain
        // string (`</ab>` closing `a` fails at the `>` check), then `>`,
        // then the entity nesting
        if !s.at(&open.q_name) {
            let open = &open.q_name;
            return Err(s.error(format!(
                "The element type \"{open}\" must be terminated by the matching end-tag \
                 \"</{open}>\"."
            )));
        }
        s.pos += open.q_name.len();
        s.skip_space();
        if s.peek() != Some('>') {
            let open = &open.q_name;
            return Err(s.end_or(&format!(
                "The end-tag for element type \"{open}\" must end with a '>' delimiter."
            )));
        }
        s.bump();
        if open.entity_level != level {
            let open = &open.q_name;
            return Err(s.error(format!(
                "The element \"{open}\" must start and end within the same entity."
            )));
        }
        let element = self.elements.pop().unwrap();
        self.close(element)
    }

    fn close(&mut self, element: OpenElement) -> SaxResult {
        self.handler
            .end_element(&element.uri, &element.local, &element.q_name)?;
        for p in &element.prefixes {
            self.handler.end_prefix_mapping(p)?;
        }
        let keep = self.bindings.len() - element.prefixes.len();
        self.bindings.truncate(keep);
        Ok(())
    }

    fn lookup(&self, prefix: &str) -> Option<&str> {
        if prefix == "xml" {
            return Some(XML_NS);
        }
        self.bindings
            .iter()
            .rev()
            .find(|(p, _)| p == prefix)
            .map(|(_, u)| u.as_str())
            // an `xmlns=""` undeclares the default namespace
            .filter(|u| !u.is_empty() || prefix.is_empty())
    }

    fn declared_type(&self, element: &str, attribute: &str) -> String {
        self.dtd
            .attlists
            .get(element)
            .and_then(|decls| decls.iter().find(|d| d.name == attribute))
            .map_or_else(|| "CDATA".to_string(), |d| d.type_.clone())
    }

    /// A quoted attribute value, normalized: references expanded, white
    /// space characters to spaces.
    fn attribute_value(&mut self, s: &mut Scanner, element: &str, attribute: &str) -> Res<String> {
        let quote = match s.peek() {
            Some(q @ ('"' | '\'')) => q,
            None => return Err(s.end_error(EOF_IN_ENTITY)),
            _ => {
                return Err(s.error(format!(
                    "Open quote is expected for attribute \"{attribute}\" associated with an  \
                     element type  \"{element}\"."
                )));
            }
        };
        s.bump();
        let mut out = String::new();
        loop {
            match s.peek() {
                None => return Err(s.end_error(EOF_IN_ENTITY)),
                Some(c) if c == quote => {
                    s.bump();
                    return Ok(out);
                }
                Some('<') => {
                    return Err(s.error(format!(
                        "The value of attribute \"{attribute}\" associated with an element type \
                         \"{element}\" must not contain the '<' character."
                    )));
                }
                Some('&') => self.value_reference(s, element, attribute, &mut out)?,
                Some(c) if !is_xml_char(c) => {
                    return Err(s.error(format!(
                        "An invalid XML character (Unicode: 0x{:x}) was found in the value of \
                         attribute \"{attribute}\" and element is \"{element}\".",
                        c as u32
                    )));
                }
                Some(c) => {
                    s.bump();
                    out.push(if matches!(c, '\t' | '\n' | '\r') {
                        ' '
                    } else {
                        c
                    });
                }
            }
        }
    }

    /// A reference in an attribute value (or a default in the DTD).
    fn value_reference(
        &mut self,
        s: &mut Scanner,
        element: &str,
        attribute: &str,
        out: &mut String,
    ) -> SaxResult {
        if s.at("&#") {
            out.push(self.char_ref(s)?);
            return Ok(());
        }
        let name = self.entity_ref_name(s)?;
        if let Some(c) = predefined(&name) {
            out.push(c);
            return Ok(());
        }
        match self.dtd.general.get(&name).cloned() {
            None => {
                if self.has_external_dtd && !self.standalone {
                    // reported as an error, expanded to nothing
                    return Ok(());
                }
                Err(s.error(format!(
                    "The entity \"{name}\" was referenced, but not declared."
                )))
            }
            Some(EntityDef::External { .. }) => Err(s.error(format!(
                "The external entity reference \"&{name};\" is not permitted in an attribute \
                 value."
            ))),
            Some(EntityDef::Internal(text)) => {
                self.check_recursion(s, &name)?;
                self.count_expansion(s, text.chars().count())?;
                self.entity_path.push(name);
                let mut entity = Scanner::entity(text);
                loop {
                    match entity.peek() {
                        None => break,
                        Some('<') => {
                            return Err(entity.error(format!(
                                "The value of attribute \"{attribute}\" associated with an \
                                 element type \"{element}\" must not contain the '<' character."
                            )));
                        }
                        Some('&') => self.value_reference(&mut entity, element, attribute, out)?,
                        Some(c) => {
                            entity.bump();
                            out.push(if matches!(c, '\t' | '\n' | '\r') {
                                ' '
                            } else {
                                c
                            });
                        }
                    }
                }
                self.entity_path.pop();
                Ok(())
            }
        }
    }

    // ----- the DTD -----

    /// `<!DOCTYPE` Name ExternalID? S? (`[` intSubset `]` S?)? `>`; then
    /// the external subset.
    fn doctype(&mut self, s: &mut Scanner) -> SaxResult {
        s.skip("<!DOCTYPE");
        if !s.skip_space() {
            return Err(s.error(
                "White space is required after \"<!DOCTYPE\" in the document type declaration.",
            ));
        }
        if s.name().is_none() {
            return Err(s.error(
                "The root element type must appear after \"<!DOCTYPE\" in the document type \
                 declaration.",
            ));
        }
        s.skip_space();
        let external = self.external_id(s, false)?;
        s.skip_space();
        if s.at("[") {
            s.skip("[");
            self.subset(s, false)?;
            s.skip_space();
        }
        if s.peek() != Some('>') {
            return Err(
                s.end_or("The document type declaration for root element type must end with '>'.")
            );
        }
        s.bump();
        if let Some((public_id, system_id)) = external {
            self.has_external_dtd = true;
            let bytes = self.resolve(public_id.as_deref(), &system_id);
            let mut sub = Scanner::entity(external_text(&bytes));
            self.subset(&mut sub, true)?;
        }
        Ok(())
    }

    /// `SYSTEM lit` or `PUBLIC lit lit`, if there; with `notation`, the
    /// system literal is optional after `PUBLIC`.
    fn external_id(
        &mut self,
        s: &mut Scanner,
        notation: bool,
    ) -> Res<Option<(Option<String>, String)>> {
        let public = if s.at("PUBLIC") {
            s.skip("PUBLIC");
            true
        } else if s.at("SYSTEM") {
            s.skip("SYSTEM");
            false
        } else {
            return Ok(None);
        };
        if !s.skip_space() {
            return Err(s.error(DTD_MARKUP));
        }
        let first = self.quoted(s, DTD_MARKUP)?;
        if !public {
            return Ok(Some((None, first)));
        }
        let spaced = s.skip_space();
        if notation && !matches!(s.peek(), Some('"' | '\'')) {
            return Ok(Some((Some(first), String::new())));
        }
        if !spaced {
            return Err(s.error("White spaces are required between publicId and systemId."));
        }
        if !matches!(s.peek(), Some('"' | '\x27')) {
            return Err(s.error(
                "The system identifier must begin with either a single or double quote character.",
            ));
        }
        let system = self.quoted(s, DTD_MARKUP)?;
        Ok(Some((Some(first), system)))
    }

    /// Markup declarations up to `]` (the internal subset) or the end of
    /// the text (`external`: the external subset or a parameter entity).
    fn subset(&mut self, s: &mut Scanner, external: bool) -> SaxResult {
        loop {
            s.skip_space();
            if s.eof() {
                if external {
                    return Ok(());
                }
                return Err(s.end_error(EOF_IN_ENTITY));
            }
            if !external && s.at("]") {
                s.skip("]");
                return Ok(());
            }
            if s.at("<!--") {
                self.comment(s)?;
            } else if s.at("<?") {
                if s.at("<?xml") && s.peek_at(5).is_some_and(is_space) && s.pos == 0 {
                    // a text declaration
                    let end = s.text.find("?>").map_or(s.text.len(), |i| i + 2);
                    s.pos = end;
                } else {
                    // checked, but not reported: Xerces' DTD handler
                    // drops them
                    self.pi_unreported(s)?;
                }
            } else if s.at("%") {
                self.pe_reference(s)?;
            } else if s.at("<!ENTITY") {
                self.entity_decl(s, external)?;
            } else if s.at("<!ATTLIST") {
                self.attlist_decl(s)?;
            } else if s.at("<!ELEMENT") {
                self.element_decl(s)?;
            } else if s.at("<!NOTATION") {
                s.skip("<!NOTATION");
                if !s.skip_space() || s.name().is_none() || !s.skip_space() {
                    return Err(s.error(DTD_MARKUP));
                }
                self.external_id(s, true)?;
                s.skip_space();
                self.decl_end(s)?;
            } else if external && s.at("<![") {
                // a conditional section: skipped, nested ones included
                self.skip_conditional(s)?;
            } else {
                if s.at("<!") {
                    // located at the unknown keyword
                    s.skip("<!");
                }
                return Err(s.error(DTD_MARKUP));
            }
        }
    }

    fn decl_end(&mut self, s: &mut Scanner) -> SaxResult {
        if s.peek() == Some('>') {
            s.bump();
            Ok(())
        } else {
            Err(s.end_or(DTD_MARKUP))
        }
    }

    fn skip_conditional(&mut self, s: &mut Scanner) -> SaxResult {
        let mut depth = 0usize;
        loop {
            if s.at("<![") {
                s.skip("<![");
                depth += 1;
            } else if s.at("]]>") {
                s.skip("]]>");
                depth -= 1;
                if depth == 0 {
                    return Ok(());
                }
            } else if s.bump().is_none() {
                return Err(s.end_error(EOF_IN_ENTITY));
            }
        }
    }

    /// `%name;` between declarations: its text is read as declarations.
    fn pe_reference(&mut self, s: &mut Scanner) -> SaxResult {
        s.skip("%");
        let Some(name) = s.name() else {
            return Err(s.error(
                "The entity name must immediately follow the '%' in the parameter entity \
                 reference.",
            ));
        };
        if !s.at(";") {
            return Err(s.end_or(&format!(
                "The parameter entity reference \"%{name};\" must end with the ';' delimiter."
            )));
        }
        s.skip(";");
        // a parameter entity reference does not excuse undeclared general
        // entities (only an external subset does)
        let text = match self.dtd.parameter.get(&name).cloned() {
            // undeclared: an error, not fatal; the rest of the DTD is read
            None => return Ok(()),
            Some(EntityDef::Internal(text)) => text,
            Some(EntityDef::External {
                public_id,
                system_id,
                ..
            }) => {
                let bytes = self.resolve(public_id.as_deref(), &system_id);
                external_text(&bytes)
            }
        };
        self.check_recursion(s, &format!("%{name}"))?;
        self.count_expansion(s, text.chars().count())?;
        self.entity_path.push(format!("%{name}"));
        let mut entity = Scanner::entity(text);
        self.subset(&mut entity, true)?;
        self.entity_path.pop();
        Ok(())
    }

    /// `<!ENTITY` S `%`? Name S (EntityValue | ExternalID NDATA?) S? `>`.
    fn entity_decl(&mut self, s: &mut Scanner, external: bool) -> SaxResult {
        s.skip("<!ENTITY");
        if !s.skip_space() {
            return Err(
                s.error("White space is required after \"<!ENTITY\" in the entity declaration.")
            );
        }
        let parameter = if s.at("%") {
            s.skip("%");
            if !s.skip_space() {
                return Err(s.error(DTD_MARKUP));
            }
            true
        } else {
            false
        };
        let Some(name) = s.name() else {
            return Err(s.error("The name of the entity is required in the entity declaration."));
        };
        if !s.skip_space() {
            return Err(s.error(format!(
                "White space is required between the entity name \"{name}\" and the definition \
                 in the entity declaration."
            )));
        }
        let def = if matches!(s.peek(), Some('"' | '\'')) {
            EntityDef::Internal(self.entity_value(s, external)?)
        } else {
            let Some((public_id, system_id)) = self.external_id(s, false)? else {
                return Err(s.error(DTD_MARKUP));
            };
            let spaced = s.skip_space();
            let mut unparsed = false;
            if spaced && s.at("NDATA") {
                if parameter {
                    return Err(s.error(DTD_MARKUP));
                }
                s.skip("NDATA");
                if !s.skip_space() || s.name().is_none() {
                    return Err(s.error(DTD_MARKUP));
                }
                unparsed = true;
            }
            EntityDef::External {
                public_id,
                system_id,
                unparsed,
            }
        };
        s.skip_space();
        self.decl_end(s)?;
        let map = if parameter {
            &mut self.dtd.parameter
        } else {
            &mut self.dtd.general
        };
        map.entry(name).or_insert(def);
        Ok(())
    }

    /// An `EntityValue`: character and parameter-entity references
    /// replaced, general entity references kept.
    fn entity_value(&mut self, s: &mut Scanner, external: bool) -> Res<String> {
        let quote = s.bump().unwrap();
        let mut out = String::new();
        loop {
            match s.peek() {
                None => return Err(s.end_error(EOF_IN_ENTITY)),
                Some(c) if c == quote => {
                    s.bump();
                    return Ok(out);
                }
                Some('&') if s.at("&#") => out.push(self.char_ref(s)?),
                Some('&') => {
                    let start = s.pos;
                    self.entity_ref_name(s)?;
                    out.push_str(&s.text[start..s.pos]);
                }
                Some('%') => {
                    if !external {
                        // located after the reference
                        s.bump();
                        let name = s.name().unwrap_or_default();
                        if s.at(";") {
                            s.skip(";");
                        }
                        return Err(s.error(format!(
                            "The parameter entity reference \"%{name};\" cannot occur within \
                             markup in the internal subset of the DTD."
                        )));
                    }
                    s.bump();
                    let name = s.name().ok_or_else(|| s.error(DTD_MARKUP))?;
                    if !s.at(";") {
                        return Err(s.error(DTD_MARKUP));
                    }
                    s.skip(";");
                    match self.dtd.parameter.get(&name).cloned() {
                        Some(EntityDef::Internal(text)) => {
                            self.count_expansion(s, text.chars().count())?;
                            out.push_str(&text);
                        }
                        Some(EntityDef::External {
                            public_id,
                            system_id,
                            ..
                        }) => {
                            let bytes = self.resolve(public_id.as_deref(), &system_id);
                            out.push_str(&external_text(&bytes));
                        }
                        None => {}
                    }
                }
                Some(c) if !is_xml_char(c) => {
                    return Err(s.error(invalid_char_message(CharContext::Dtd, c)));
                }
                Some(c) => {
                    s.bump();
                    out.push(c);
                }
            }
        }
    }

    /// `<!ELEMENT` S Name S contentspec S? `>`: records element-only
    /// content.
    fn element_decl(&mut self, s: &mut Scanner) -> SaxResult {
        s.skip("<!ELEMENT");
        if !s.skip_space() {
            return Err(s.error(DTD_MARKUP));
        }
        let Some(name) = s.name() else {
            return Err(s.error(DTD_MARKUP));
        };
        if !s.skip_space() {
            return Err(s.error(DTD_MARKUP));
        }
        let start = s.pos;
        loop {
            match s.peek() {
                None => return Err(s.end_error(EOF_IN_ENTITY)),
                Some('>') => break,
                Some(_) => {
                    s.bump();
                }
            }
        }
        let spec = s.text[start..s.pos].trim().to_string();
        s.bump();
        if spec.starts_with('(') && !spec.contains("#PCDATA") {
            self.dtd.element_only.insert(name);
        }
        Ok(())
    }

    /// `<!ATTLIST` S Name AttDef* S? `>`.
    fn attlist_decl(&mut self, s: &mut Scanner) -> SaxResult {
        s.skip("<!ATTLIST");
        if !s.skip_space() {
            return Err(s.error(DTD_MARKUP));
        }
        let Some(element) = s.name() else {
            return Err(s.error(DTD_MARKUP));
        };
        loop {
            let spaced = s.skip_space();
            if s.peek() == Some('>') {
                s.bump();
                return Ok(());
            }
            if !spaced {
                return Err(s.end_or(DTD_MARKUP));
            }
            let Some(name) = s.name() else {
                return Err(s.end_or(DTD_MARKUP));
            };
            if !s.skip_space() {
                return Err(s.error(DTD_MARKUP));
            }
            let type_ = if s.at("(") {
                self.enumeration(s)?;
                "NMTOKEN".to_string()
            } else {
                let Some(t) = s.name() else {
                    return Err(s.error(DTD_MARKUP));
                };
                if !matches!(
                    t.as_str(),
                    "CDATA"
                        | "ID"
                        | "IDREF"
                        | "IDREFS"
                        | "ENTITY"
                        | "ENTITIES"
                        | "NMTOKEN"
                        | "NMTOKENS"
                        | "NOTATION"
                ) {
                    return Err(s.error(DTD_MARKUP));
                }
                if t == "NOTATION" {
                    if !s.skip_space() {
                        return Err(s.error(DTD_MARKUP));
                    }
                    self.enumeration(s)?;
                }
                t
            };
            if !s.skip_space() {
                return Err(s.error(DTD_MARKUP));
            }
            let default = if s.at("#REQUIRED") {
                s.skip("#REQUIRED");
                None
            } else if s.at("#IMPLIED") {
                s.skip("#IMPLIED");
                None
            } else {
                if s.at("#FIXED") {
                    s.skip("#FIXED");
                    if !s.skip_space() {
                        return Err(s.error(DTD_MARKUP));
                    }
                }
                let value = self.attribute_value(s, &element, &name)?;
                Some(if type_ == "CDATA" {
                    value
                } else {
                    collapse_spaces(&value)
                })
            };
            let decls = self.dtd.attlists.entry(element.clone()).or_default();
            if !decls.iter().any(|d| d.name == name) {
                decls.push(AttDecl {
                    name,
                    type_,
                    default,
                });
            }
        }
    }

    /// `(` S? Nmtoken (S? `|` S? Nmtoken)* S? `)`.
    fn enumeration(&mut self, s: &mut Scanner) -> SaxResult {
        if s.bump() != Some('(') {
            return Err(s.error(DTD_MARKUP));
        }
        loop {
            s.skip_space();
            if s.nmtoken().is_none() {
                return Err(s.end_or(DTD_MARKUP));
            }
            s.skip_space();
            match s.bump() {
                Some('|') => {}
                Some(')') => return Ok(()),
                None => return Err(s.end_error(EOF_IN_ENTITY)),
                Some(_) => return Err(s.error(DTD_MARKUP)),
            }
        }
    }
}

impl Scanner {
    /// `message` here, or the end-of-text error at the end.
    fn end_or(&self, message: &str) -> TikaError {
        if self.eof() {
            self.end_error(EOF_IN_ENTITY)
        } else {
            self.error(message)
        }
    }
}

fn predefined(name: &str) -> Option<char> {
    Some(match name {
        "lt" => '<',
        "gt" => '>',
        "amp" => '&',
        "apos" => '\'',
        "quot" => '"',
        _ => return None,
    })
}

/// Non-CDATA attribute normalization: trimmed, inner spaces collapsed.
fn collapse_spaces(value: &str) -> String {
    value
        .split(' ')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn group_thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Checks an `xmlns` / `xmlns:prefix` binding.
fn check_binding(s: &Scanner, prefix: &str, uri: &str) -> SaxResult {
    if prefix == "xmlns" || uri == XMLNS_NS {
        return Err(s.error(
            "The prefix \"xmlns\" cannot be bound to any namespace explicitly; neither can the \
             namespace for \"xmlns\" be bound to any prefix explicitly.",
        ));
    }
    if (prefix == "xml") != (uri == XML_NS) {
        return Err(s.error(
            "The prefix \"xml\" cannot be bound to any namespace other than its usual namespace; \
             neither can the namespace for \"xml\" be bound to any prefix other than \"xml\".",
        ));
    }
    if prefix.is_empty() {
        return Ok(());
    }
    if uri.is_empty() {
        return Err(s.error(format!(
            "The value of the attribute \"prefix=\"xmlns\",localpart=\"{prefix}\",rawname=\"xmlns:{prefix}\"\" \
             is invalid. Prefixed namespace bindings may not be empty."
        )));
    }
    Ok(())
}

/// A qualified name as prefix and local part.
fn split_q_name<'n>(s: &Scanner, name: &'n str) -> Res<(Option<&'n str>, &'n str)> {
    match name.split_once(':') {
        None => Ok((None, name)),
        Some((p, l))
            if !p.is_empty()
                && !l.is_empty()
                && !l.contains(':')
                && l.chars().next().is_some_and(is_name_start) =>
        {
            Ok((Some(p), l))
        }
        _ => Err(s.error(format!(
            "The qualified name \"{name}\" is not a legal QName."
        ))),
    }
}

/// An external entity's bytes as text: a leading text declaration's
/// encoding honoured, line ends normalized.
fn external_text(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    let decoded = decode(bytes).map(|d| d.text).unwrap_or_default();
    let text = normalize_newlines(&decoded, false);
    if text.starts_with("<?xml")
        && text[5..].starts_with(is_space)
        && let Some(end) = text.find("?>")
    {
        return text[end + 2..].to_string();
    }
    text
}
