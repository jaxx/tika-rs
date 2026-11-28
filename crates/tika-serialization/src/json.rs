// SPDX-License-Identifier: Apache-2.0

//! The JSON Tika's serializers need from Jackson: a strict reader held to
//! [`StreamReadConstraints`] (Jackson's default `JsonFactory` features: no
//! comments, single quotes, `NaN`, leading zeros or unescaped control
//! characters), a token tree that keeps number text and duplicate keys
//! (Jackson's `TokenBuffer`), and a writer producing Jackson's compact
//! and `DefaultPrettyPrinter` forms byte for byte.

use std::fmt::Write as _;
use std::io;

/// Jackson `StreamReadConstraints`: the limits a document must meet to be
/// read. Depth counts nested arrays and objects; string and number lengths
/// count UTF-16 units, as Java's `String.length()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamReadConstraints {
    pub max_nesting_depth: usize,
    pub max_string_length: usize,
    pub max_number_length: usize,
}

impl Default for StreamReadConstraints {
    /// Jackson 2.x's defaults.
    fn default() -> Self {
        StreamReadConstraints {
            max_nesting_depth: 1000,
            max_string_length: 20_000_000,
            max_number_length: 1000,
        }
    }
}

/// A parsed JSON value, as Jackson's token stream: numbers keep their text,
/// objects keep every member in order, duplicates included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Value {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}

impl Value {
    /// Jackson `getText()` of a scalar token.
    pub(crate) fn scalar_text(&self) -> Option<&str> {
        match self {
            Value::Null => Some("null"),
            Value::Bool(true) => Some("true"),
            Value::Bool(false) => Some("false"),
            Value::Number(n) => Some(n),
            Value::String(s) => Some(s),
            Value::Array(_) | Value::Object(_) => None,
        }
    }
}

pub(crate) fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

/// A strict JSON reader over a string.
pub(crate) struct Reader<'a> {
    text: &'a str,
    pos: usize,
    depth: usize,
    constraints: StreamReadConstraints,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(text: &'a str, constraints: StreamReadConstraints) -> Self {
        Reader {
            text,
            pos: 0,
            depth: 0,
            constraints,
        }
    }

    fn bytes(&self) -> &'a [u8] {
        self.text.as_bytes()
    }

    pub(crate) fn skip_ws(&mut self) {
        while let Some(b' ' | b'\t' | b'\n' | b'\r') = self.bytes().get(self.pos) {
            self.pos += 1;
        }
    }

    /// The next non-whitespace byte, not consumed.
    pub(crate) fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes().get(self.pos).copied()
    }

    pub(crate) fn at_end(&mut self) -> bool {
        self.peek().is_none()
    }

    fn error(&self, what: &str) -> io::Error {
        invalid(format!("{what} at offset {}", self.pos))
    }

    fn expect(&mut self, b: u8) -> io::Result<()> {
        match self.peek() {
            Some(c) if c == b => {
                self.pos += 1;
                Ok(())
            }
            Some(c) => Err(self.error(&format!(
                "Unexpected character ('{}'): expected '{}'",
                c as char, b as char
            ))),
            None => Err(self.error("Unexpected end-of-input")),
        }
    }

    fn enter(&mut self) -> io::Result<()> {
        self.depth += 1;
        if self.depth > self.constraints.max_nesting_depth {
            return Err(invalid(format!(
                "Document nesting depth ({}) exceeds the maximum allowed ({})",
                self.depth, self.constraints.max_nesting_depth
            )));
        }
        Ok(())
    }

    /// One value.
    pub(crate) fn value(&mut self) -> io::Result<Value> {
        match self.peek() {
            None => Err(self.error("Unexpected end-of-input")),
            Some(b'{') => {
                self.pos += 1;
                self.enter()?;
                let mut members = Vec::new();
                if self.peek() == Some(b'}') {
                    self.pos += 1;
                } else {
                    loop {
                        if self.peek() != Some(b'"') {
                            return Err(self.error(
                                "Unexpected character: was expecting double-quote to start \
                                 field name",
                            ));
                        }
                        let name = self.string()?;
                        self.expect(b':')?;
                        let v = self.value()?;
                        members.push((name, v));
                        match self.peek() {
                            Some(b',') => self.pos += 1,
                            Some(b'}') => {
                                self.pos += 1;
                                break;
                            }
                            None => return Err(self.error("Unexpected end-of-input")),
                            Some(_) => {
                                return Err(self.error(
                                    "Unexpected character: was expecting comma to separate \
                                     Object entries",
                                ));
                            }
                        }
                    }
                }
                self.depth -= 1;
                Ok(Value::Object(members))
            }
            Some(b'[') => {
                self.pos += 1;
                self.enter()?;
                let mut items = Vec::new();
                if self.peek() == Some(b']') {
                    self.pos += 1;
                } else {
                    loop {
                        items.push(self.value()?);
                        match self.peek() {
                            Some(b',') => self.pos += 1,
                            Some(b']') => {
                                self.pos += 1;
                                break;
                            }
                            None => return Err(self.error("Unexpected end-of-input")),
                            Some(_) => {
                                return Err(self.error(
                                    "Unexpected character: was expecting comma to separate \
                                     Array entries",
                                ));
                            }
                        }
                    }
                }
                self.depth -= 1;
                Ok(Value::Array(items))
            }
            Some(b'"') => self.string().map(Value::String),
            Some(b't') => self.literal("true", Value::Bool(true)),
            Some(b'f') => self.literal("false", Value::Bool(false)),
            Some(b'n') => self.literal("null", Value::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(c) => Err(self.error(&format!(
                "Unexpected character ('{}'): expected a valid value",
                c as char
            ))),
        }
    }

    fn literal(&mut self, word: &str, v: Value) -> io::Result<Value> {
        if self.text[self.pos..].starts_with(word) {
            self.pos += word.len();
            // Jackson: a token must end at a separator
            if let Some(&c) = self.bytes().get(self.pos)
                && (c.is_ascii_alphanumeric() || c == b'_')
            {
                return Err(self.error("Unrecognized token"));
            }
            Ok(v)
        } else {
            Err(self.error("Unrecognized token"))
        }
    }

    /// `-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?`, within the length
    /// limit.
    fn number(&mut self) -> io::Result<Value> {
        let b = self.bytes();
        let start = self.pos;
        let mut i = start;
        if b.get(i) == Some(&b'-') {
            i += 1;
        }
        let int_start = i;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        let int_len = i - int_start;
        if int_len == 0 {
            self.pos = i;
            return Err(self.error("Unexpected character: expected digit"));
        }
        if int_len > 1 && b[int_start] == b'0' {
            self.pos = i;
            return Err(self.error("Invalid numeric value: Leading zeroes not allowed"));
        }
        let mut float = false;
        if b.get(i) == Some(&b'.') {
            i += 1;
            let f = i;
            while b.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1;
            }
            if i == f {
                self.pos = i;
                return Err(
                    self.error("Unexpected character: Decimal point not followed by a digit")
                );
            }
            float = true;
        }
        if let Some(b'e' | b'E') = b.get(i) {
            i += 1;
            if let Some(b'+' | b'-') = b.get(i) {
                i += 1;
            }
            let e = i;
            while b.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1;
            }
            if i == e {
                self.pos = i;
                return Err(
                    self.error("Unexpected character: Exponent indicator not followed by a digit")
                );
            }
            float = true;
        }
        // Jackson validates the integer digits, or a float's whole text
        let len = if float { i - start } else { int_len };
        if len > self.constraints.max_number_length {
            return Err(invalid(format!(
                "Number value length ({len}) exceeds the maximum allowed ({})",
                self.constraints.max_number_length
            )));
        }
        self.pos = i;
        if let Some(&c) = b.get(i)
            && (c.is_ascii_alphanumeric() || c == b'_' || c == b'.')
        {
            return Err(self.error("Unexpected character: expected a separator after a number"));
        }
        Ok(Value::Number(self.text[start..i].to_string()))
    }

    fn hex4(&mut self) -> io::Result<u16> {
        let s = self
            .text
            .get(self.pos..self.pos + 4)
            .ok_or_else(|| self.error("Unexpected end-of-input in a \\u escape"))?;
        let v = u16::from_str_radix(s, 16)
            .ok()
            .filter(|_| s.bytes().all(|c| c.is_ascii_hexdigit()))
            .ok_or_else(|| self.error("Unexpected character in a \\u escape"))?;
        self.pos += 4;
        Ok(v)
    }

    /// A string token; the cursor is at the opening quote.
    fn string(&mut self) -> io::Result<String> {
        self.pos += 1;
        let mut out = String::new();
        let mut units = 0usize;
        loop {
            let b = self.bytes();
            let run = self.pos;
            while let Some(&c) = b.get(self.pos) {
                if c == b'"' || c == b'\\' || c < 0x20 {
                    break;
                }
                self.pos += 1;
            }
            let chunk = &self.text[run..self.pos];
            units += chunk.chars().map(char::len_utf16).sum::<usize>();
            out.push_str(chunk);
            match b.get(self.pos) {
                None => return Err(self.error("Unexpected end-of-input in a String value")),
                Some(b'"') => {
                    self.pos += 1;
                    break;
                }
                Some(b'\\') => {
                    self.pos += 1;
                    let Some(&e) = b.get(self.pos) else {
                        return Err(self.error("Unexpected end-of-input in a String value"));
                    };
                    self.pos += 1;
                    let c = match e {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let hi = self.hex4()?;
                            if (0xD800..0xDC00).contains(&hi)
                                && self.text[self.pos..].starts_with("\\u")
                            {
                                let save = self.pos;
                                self.pos += 2;
                                let lo = self.hex4()?;
                                if (0xDC00..0xE000).contains(&lo) {
                                    units += 2;
                                    let cp = 0x10000
                                        + ((u32::from(hi) - 0xD800) << 10)
                                        + (u32::from(lo) - 0xDC00);
                                    out.push(char::from_u32(cp).expect("a valid pair"));
                                    continue;
                                }
                                self.pos = save;
                            }
                            // a lone surrogate (a Java String holds it): U+FFFD
                            char::from_u32(u32::from(hi)).unwrap_or('\u{FFFD}')
                        }
                        _ => {
                            return Err(self
                                .error(&format!("Unrecognized character escape '{}'", e as char)));
                        }
                    };
                    units += c.len_utf16();
                    out.push(c);
                }
                Some(_) => {
                    return Err(self.error(
                        "Illegal unquoted character: has to be escaped using backslash to be \
                         included in string value",
                    ));
                }
            }
            if units > self.constraints.max_string_length {
                return Err(invalid(format!(
                    "String value length ({units}) exceeds the maximum allowed ({})",
                    self.constraints.max_string_length
                )));
            }
        }
        if units > self.constraints.max_string_length {
            return Err(invalid(format!(
                "String value length ({units}) exceeds the maximum allowed ({})",
                self.constraints.max_string_length
            )));
        }
        Ok(out)
    }
}

/// Parses `text` as exactly one JSON document (whitespace around it only).
pub(crate) fn parse_one(text: &str, constraints: StreamReadConstraints) -> io::Result<Value> {
    let mut r = Reader::new(text, constraints);
    let v = r.value()?;
    if !r.at_end() {
        return Err(invalid("trailing content after the JSON document"));
    }
    Ok(v)
}

/// Jackson's `JsonGenerator` over a string: compact, or
/// `DefaultPrettyPrinter` (objects indent two spaces per level and break
/// lines, arrays stay on one line as `[ a, b ]`, `{ }` and `[ ]` when
/// empty, `"name" : value`). Lines end with `\n`.
pub(crate) struct Generator {
    pub(crate) out: String,
    pretty: bool,
    /// Object depth, for the indent.
    nesting: usize,
}

impl Generator {
    pub(crate) fn new(pretty: bool) -> Self {
        Generator {
            out: String::new(),
            pretty,
            nesting: 0,
        }
    }

    fn newline_indent(&mut self) {
        self.out.push('\n');
        for _ in 0..self.nesting {
            self.out.push_str("  ");
        }
    }

    /// `{`; the members are written with [`field`](Self::field).
    pub(crate) fn start_object(&mut self) {
        self.out.push('{');
        self.nesting += 1;
    }

    /// Before the `index`th member: the separator and the name.
    pub(crate) fn field(&mut self, index: usize, name: &str) {
        if index > 0 {
            self.out.push(',');
        }
        if self.pretty {
            self.newline_indent();
        }
        write_string(&mut self.out, name);
        self.out.push_str(if self.pretty { " : " } else { ":" });
    }

    pub(crate) fn end_object(&mut self, count: usize) {
        self.nesting -= 1;
        if self.pretty {
            if count > 0 {
                self.newline_indent();
            } else {
                self.out.push(' ');
            }
        }
        self.out.push('}');
    }

    pub(crate) fn start_array(&mut self) {
        self.out.push('[');
    }

    /// Before the `index`th element.
    pub(crate) fn element(&mut self, index: usize) {
        if index > 0 {
            self.out.push(',');
        }
        if self.pretty {
            self.out.push(' ');
        }
    }

    pub(crate) fn end_array(&mut self, count: usize) {
        if self.pretty {
            // `[ a ]`, and `[ ]` when empty
            let _ = count;
            self.out.push(' ');
        }
        self.out.push(']');
    }

    pub(crate) fn string(&mut self, s: &str) {
        write_string(&mut self.out, s);
    }

    /// A number or literal, written as is.
    pub(crate) fn raw(&mut self, s: &str) {
        self.out.push_str(s);
    }

    pub(crate) fn null(&mut self) {
        self.out.push_str("null");
    }

    /// A token tree (Jackson `TokenBuffer.serialize`).
    pub(crate) fn value(&mut self, v: &Value) {
        match v {
            Value::Null => self.null(),
            Value::Bool(b) => self.raw(if *b { "true" } else { "false" }),
            Value::Number(n) => self.raw(n),
            Value::String(s) => self.string(s),
            Value::Array(items) => {
                self.start_array();
                for (i, item) in items.iter().enumerate() {
                    self.element(i);
                    self.value(item);
                }
                self.end_array(items.len());
            }
            Value::Object(members) => {
                self.start_object();
                for (i, (name, item)) in members.iter().enumerate() {
                    self.field(i, name);
                    self.value(item);
                }
                self.end_object(members.len());
            }
        }
    }
}

/// Jackson's string escaping: `"` and `\`, the short forms `\b \t \n \f
/// \r`, other controls as `\u00XX` (upper-case hex); everything else,
/// `/`, DEL and non-ASCII included, as is.
fn write_string(out: &mut String, s: &str) {
    out.push('"');
    let mut run = 0;
    for (i, c) in s.char_indices() {
        let esc = match c {
            '"' => "\\\"",
            '\\' => "\\\\",
            '\u{8}' => "\\b",
            '\t' => "\\t",
            '\n' => "\\n",
            '\u{c}' => "\\f",
            '\r' => "\\r",
            c if (c as u32) < 0x20 => "",
            _ => continue,
        };
        out.push_str(&s[run..i]);
        if esc.is_empty() {
            let _ = write!(out, "\\u{:04X}", c as u32);
        } else {
            out.push_str(esc);
        }
        run = i + c.len_utf8();
    }
    out.push_str(&s[run..]);
    out.push('"');
}

/// Jackson's compact form of a value (`MetadataDeserializer.toJson`).
pub(crate) fn to_compact(v: &Value) -> String {
    let mut g = Generator::new(false);
    g.value(v);
    g.out
}
