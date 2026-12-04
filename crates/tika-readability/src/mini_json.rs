// SPDX-License-Identifier: Apache-2.0

//! Port of `MiniJson.java`: a strict JSON reader with JS `JSON.parse`'s
//! acceptance, so JSON-LD the browser rejects is rejected here too.

/// A JSON value. Objects keep their keys in first-seen order, a repeated
/// key taking the last value (Java: a `LinkedHashMap`); JSON `null` is
/// [`Value::Null`], distinct from a missing key.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}

impl Value {
    /// `map.get(key)` of an object; `None` for a missing key or another
    /// value.
    pub(crate) fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
}

const MAX_DEPTH: usize = 256;

/// Parses `text`; the error names what was wrong and where.
pub(crate) fn parse(text: &str) -> Result<Value, String> {
    let mut p = Parser {
        s: text.chars().collect(),
        pos: 0,
    };
    p.ws();
    let v = p.value(0)?;
    p.ws();
    if p.pos != p.s.len() {
        return Err(p.error("trailing content"));
    }
    Ok(v)
}

struct Parser {
    s: Vec<char>,
    pos: usize,
}

impl Parser {
    fn value(&mut self, depth: usize) -> Result<Value, String> {
        if depth > MAX_DEPTH {
            return Err(self.error("too deep"));
        }
        let Some(&c) = self.s.get(self.pos) else {
            return Err(self.error("unexpected end"));
        };
        match c {
            '{' => self.object(depth),
            '[' => self.array(depth),
            '"' => self.string().map(Value::String),
            't' => self.literal("true", Value::Bool(true)),
            'f' => self.literal("false", Value::Bool(false)),
            'n' => self.literal("null", Value::Null),
            c if c == '-' || c.is_ascii_digit() => self.number(),
            _ => Err(self.error("unexpected character")),
        }
    }

    fn object(&mut self, depth: usize) -> Result<Value, String> {
        let mut m: Vec<(String, Value)> = Vec::new();
        self.pos += 1;
        self.ws();
        if self.peek() == '}' {
            self.pos += 1;
            return Ok(Value::Object(m));
        }
        loop {
            self.ws();
            if self.peek() != '"' {
                return Err(self.error("expected key"));
            }
            let k = self.string()?;
            self.ws();
            self.expect(':')?;
            self.ws();
            let v = self.value(depth + 1)?;
            match m.iter_mut().find(|(key, _)| *key == k) {
                Some(slot) => slot.1 = v,
                None => m.push((k, v)),
            }
            self.ws();
            match self.next()? {
                '}' => return Ok(Value::Object(m)),
                ',' => {}
                _ => return Err(self.error("expected , or }")),
            }
        }
    }

    fn array(&mut self, depth: usize) -> Result<Value, String> {
        let mut l = Vec::new();
        self.pos += 1;
        self.ws();
        if self.peek() == ']' {
            self.pos += 1;
            return Ok(Value::Array(l));
        }
        loop {
            self.ws();
            l.push(self.value(depth + 1)?);
            self.ws();
            match self.next()? {
                ']' => return Ok(Value::Array(l)),
                ',' => {}
                _ => return Err(self.error("expected , or ]")),
            }
        }
    }

    /// A string. `\uXXXX` escapes are UTF-16 units: a surrogate pair joins,
    /// a lone surrogate (which a Rust string cannot hold) is U+FFFD.
    fn string(&mut self) -> Result<String, String> {
        self.expect('"')?;
        let mut units: Vec<u16> = Vec::new();
        loop {
            let c = self.next()?;
            if c == '"' {
                return Ok(String::from_utf16_lossy(&units));
            }
            if (c as u32) < 0x20 {
                return Err(self.error("control character in string"));
            }
            if c != '\\' {
                let mut buf = [0u16; 2];
                units.extend_from_slice(c.encode_utf16(&mut buf));
                continue;
            }
            let e = self.next()?;
            let unit = match e {
                '"' | '\\' | '/' => e as u16,
                'b' => 0x08,
                'f' => 0x0C,
                'n' => u16::from(b'\n'),
                'r' => u16::from(b'\r'),
                't' => u16::from(b'\t'),
                'u' => {
                    if self.pos + 4 > self.s.len() {
                        return Err(self.error("bad unicode escape"));
                    }
                    let hex: String = self.s[self.pos..self.pos + 4].iter().collect();
                    // Integer.parseInt(hex, 16), which takes a sign; the
                    // cast to char keeps the low 16 bits
                    let v = i32::from_str_radix(&hex, 16)
                        .map_err(|_| self.error("bad unicode escape"))?;
                    self.pos += 4;
                    v as u16
                }
                _ => return Err(self.error("bad escape")),
            };
            units.push(unit);
        }
    }

    fn number(&mut self) -> Result<Value, String> {
        let start = self.pos;
        if self.peek() == '-' {
            self.pos += 1;
        }
        if self.peek() == '0' {
            self.pos += 1;
        } else if self.peek().is_ascii_digit() {
            while self.peek().is_ascii_digit() {
                self.pos += 1;
            }
        } else {
            return Err(self.error("bad number"));
        }
        if self.peek() == '.' {
            self.pos += 1;
            if !self.peek().is_ascii_digit() {
                return Err(self.error("bad number"));
            }
            while self.peek().is_ascii_digit() {
                self.pos += 1;
            }
        }
        if self.peek() == 'e' || self.peek() == 'E' {
            self.pos += 1;
            if self.peek() == '+' || self.peek() == '-' {
                self.pos += 1;
            }
            if !self.peek().is_ascii_digit() {
                return Err(self.error("bad number"));
            }
            while self.peek().is_ascii_digit() {
                self.pos += 1;
            }
        }
        let text: String = self.s[start..self.pos].iter().collect();
        text.parse()
            .map(Value::Number)
            .map_err(|_| self.error("bad number"))
    }

    fn literal(&mut self, word: &str, v: Value) -> Result<Value, String> {
        let n = word.chars().count();
        if self.s.len() < self.pos + n
            || !self.s[self.pos..self.pos + n]
                .iter()
                .copied()
                .eq(word.chars())
        {
            return Err(self.error("bad literal"));
        }
        self.pos += n;
        Ok(v)
    }

    fn ws(&mut self) {
        while matches!(self.s.get(self.pos), Some(' ' | '\t' | '\n' | '\r')) {
            self.pos += 1;
        }
    }

    fn peek(&self) -> char {
        self.s.get(self.pos).copied().unwrap_or('\0')
    }

    fn next(&mut self) -> Result<char, String> {
        let c = *self
            .s
            .get(self.pos)
            .ok_or_else(|| self.error("unexpected end"))?;
        self.pos += 1;
        Ok(c)
    }

    fn expect(&mut self, c: char) -> Result<(), String> {
        if self.next()? != c {
            return Err(self.error(&format!("expected {c}")));
        }
        Ok(())
    }

    fn error(&self, msg: &str) -> String {
        format!("{msg} at {}", self.pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_json_ld() {
        let v = parse(r#"{"@type":"NewsArticle","a":[1,-2.5e3,null,true],"a":"xé😀"}"#).unwrap();
        assert_eq!(Some(&Value::String("NewsArticle".into())), v.get("@type"));
        assert_eq!(Some(&Value::String("x\u{e9}\u{1F600}".into())), v.get("a"));
        assert!(parse("[1,]").is_err());
        assert!(parse("{\"a\":1} x").is_err());
        assert!(parse("01").is_err());
    }
}
