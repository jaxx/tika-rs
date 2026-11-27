// SPDX-License-Identifier: Apache-2.0

//! `java.util.regex` semantics for patterns run over ISO-8859-1 text (what
//! `MagicDetector` does: bytes decoded as Latin-1, then `Matcher.region` +
//! `lookingAt`).
//!
//! fancy-regex supplies the structure Java has and the `regex` crate lacks
//! (backreferences, lookaround, atomic groups, possessive quantifiers). Its
//! Unicode-aware classes, case folding and line terminators differ from
//! Java's, so they are never used directly:
//!
//! - the text maps bytes `0x80..=0xFF` to private-use code points
//!   (`MAP_BASE + b`), which have no case and belong to no Unicode class;
//! - every Java class, class escape, `.`, and literal (with Java's
//!   case-insensitive rules) is resolved here to an explicit set over the
//!   256 Latin-1 characters and emitted as a class of mapped code points;
//! - `^`, `$`, `\Z`, `\b`, `\B`, `\R` become lookaround constructions with
//!   Java's line-terminator and word rules.
//!
//! The match runs on the region's slice, which gives Java's default opaque,
//! anchoring region bounds.

use std::fmt;
use std::sync::OnceLock;

use crate::java::lang;

/// `Pattern.UNIX_LINES`.
pub const UNIX_LINES: u32 = 0x01;
/// `Pattern.CASE_INSENSITIVE`.
pub const CASE_INSENSITIVE: u32 = 0x02;
/// `Pattern.COMMENTS`.
pub const COMMENTS: u32 = 0x04;
/// `Pattern.MULTILINE`.
pub const MULTILINE: u32 = 0x08;
/// `Pattern.DOTALL`.
pub const DOTALL: u32 = 0x20;
/// `Pattern.UNICODE_CASE`.
pub const UNICODE_CASE: u32 = 0x40;
/// `Pattern.UNICODE_CHARACTER_CLASS`.
pub const UNICODE_CHARACTER_CLASS: u32 = 0x100;

/// Where bytes `0x80..=0xFF` live in the matched text.
const MAP_BASE: u32 = 0xF_0000;

/// `PatternSyntaxException` (unchecked in Java): the description and the
/// pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternSyntaxError {
    pub description: String,
    pub pattern: String,
}

impl fmt::Display for PatternSyntaxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}\n{}", self.description, self.pattern)
    }
}

impl std::error::Error for PatternSyntaxError {}

/// ISO-8859-1 text prepared for [`Latin1Regex`]; indices are byte (= Java
/// char) positions.
#[derive(Debug, Clone)]
pub struct Latin1Text {
    text: String,
    /// `offsets[i]` is the UTF-8 offset of char `i`; one extra entry at the end.
    offsets: Vec<usize>,
}

impl Latin1Text {
    pub fn new(bytes: &[u8]) -> Self {
        let mut text = String::with_capacity(bytes.len());
        let mut offsets = Vec::with_capacity(bytes.len() + 1);
        for &b in bytes {
            offsets.push(text.len());
            text.push(map_char(u32::from(b)));
        }
        offsets.push(text.len());
        Latin1Text { text, offsets }
    }

    pub fn len(&self) -> usize {
        self.offsets.len() - 1
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn map_char(c: u32) -> char {
    let mapped = if c < 0x80 { c } else { MAP_BASE + c };
    char::from_u32(mapped).expect("mapped Latin-1")
}

/// A compiled Java pattern for Latin-1 text.
pub struct Latin1Regex {
    pattern: String,
    regex: fancy_regex::Regex,
}

impl fmt::Debug for Latin1Regex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Latin1Regex").field(&self.pattern).finish()
    }
}

impl Latin1Regex {
    /// `Pattern.compile(pattern, flags)`.
    pub fn compile(pattern: &str, flags: u32) -> Result<Self, PatternSyntaxError> {
        let err = |description: String| PatternSyntaxError {
            description,
            pattern: pattern.to_string(),
        };
        let translated = Translator::new(pattern, flags).translate().map_err(err)?;
        let regex = fancy_regex::Regex::new(&translated).map_err(|e| err(e.to_string()))?;
        Ok(Latin1Regex {
            pattern: pattern.to_string(),
            regex,
        })
    }

    pub fn pattern(&self) -> &str {
        &self.pattern
    }

    /// `matcher(text).region(from, to).lookingAt()`. A match that exceeds
    /// fancy-regex's backtracking limit counts as no match (Java has no
    /// limit) and is logged.
    pub fn looking_at(&self, text: &Latin1Text, from: usize, to: usize) -> bool {
        assert!(
            from <= to && to <= text.len(),
            "region [{from},{to}) of {}",
            text.len()
        );
        let slice = &text.text[text.offsets[from]..text.offsets[to]];
        match self.regex.is_match(slice) {
            Ok(m) => m,
            Err(e) => {
                log::warn!("regex {:?} gave up: {e}", self.pattern);
                false
            }
        }
    }
}

/// Membership of the 256 Latin-1 characters.
type Set = [bool; 256];

const EMPTY: Set = [false; 256];

fn set_of(pred: impl Fn(u32) -> bool) -> Set {
    let mut s = EMPTY;
    for (c, slot) in s.iter_mut().enumerate() {
        *slot = pred(c as u32);
    }
    s
}

fn union(a: &Set, b: &Set) -> Set {
    set_of(|c| a[c as usize] || b[c as usize])
}

fn intersect(a: &Set, b: &Set) -> Set {
    set_of(|c| a[c as usize] && b[c as usize])
}

fn complement(a: &Set) -> Set {
    set_of(|c| !a[c as usize])
}

fn of_chars(chars: &[u32]) -> Set {
    set_of(|c| chars.contains(&c))
}

/// Latin-1 members of the Unicode property `\p{prop}` (regex-crate syntax).
fn unicode(prop: &str) -> Option<Set> {
    let re = regex::Regex::new(&format!(r"\A\p{{{prop}}}\z")).ok()?;
    Some(set_of(|c| {
        let ch = char::from_u32(c).expect("Latin-1");
        let mut buf = [0u8; 4];
        re.is_match(ch.encode_utf8(&mut buf))
    }))
}

fn unicode_all(props: &[&str]) -> Set {
    props.iter().fold(EMPTY, |acc, p| {
        union(&acc, &unicode(p).expect("known property"))
    })
}

fn ascii_lower(c: u32) -> u32 {
    if (0x41..=0x5A).contains(&c) {
        c + 0x20
    } else {
        c
    }
}

fn ascii_upper(c: u32) -> u32 {
    if (0x61..=0x7A).contains(&c) {
        c - 0x20
    } else {
        c
    }
}

fn is_ascii_alpha(c: u32) -> bool {
    (0x41..=0x5A).contains(&c) || (0x61..=0x7A).contains(&c)
}

fn ascii_range(ranges: &[(u8, u8)]) -> Set {
    set_of(|c| {
        ranges
            .iter()
            .any(|&(lo, hi)| (u32::from(lo)..=u32::from(hi)).contains(&c))
    })
}

fn ascii_word() -> Set {
    ascii_range(&[(b'a', b'z'), (b'A', b'Z'), (b'0', b'9'), (b'_', b'_')])
}

fn unicode_word() -> Set {
    unicode_all(&["Alphabetic", "Mn", "Me", "Mc", "Nd", "Pc", "Join_Control"])
}

fn cased() -> Set {
    unicode_all(&["Lowercase", "Uppercase", "Lt"])
}

/// The regex text for a set of Latin-1 characters, in mapped code points.
fn emit_set(set: &Set) -> String {
    let count = set.iter().filter(|&&b| b).count();
    if count == 0 {
        return r"[^\x{0}-\x{10FFFF}]".to_string();
    }
    let esc = |c: usize| format!(r"\x{{{:X}}}", u32::from(map_char(c as u32)));
    if count == 1 {
        return esc(set.iter().position(|&b| b).expect("one"));
    }
    let mut out = String::from("[");
    for (lo_bound, hi_bound) in [(0usize, 0x80usize), (0x80, 0x100)] {
        let mut c = lo_bound;
        while c < hi_bound {
            if !set[c] {
                c += 1;
                continue;
            }
            let start = c;
            while c + 1 < hi_bound && set[c + 1] {
                c += 1;
            }
            out.push_str(&esc(start));
            if c > start {
                out.push('-');
                out.push_str(&esc(c));
            }
            c += 1;
        }
    }
    out.push(']');
    out
}

/// What a backslash escape stands for (transient; boxing the set buys nothing).
#[allow(clippy::large_enum_variant)]
enum Escape {
    Char(u32),
    Class(Set),
    /// Already-translated regex text (anchors, backreferences, `\R`).
    Raw(String),
    /// `\Q`: the quoted chars.
    Quote(Vec<u32>),
}

struct Translator {
    chars: Vec<u32>,
    pos: usize,
    flags: u32,
    groups_opened: usize,
    /// Backreferences by number, resolved once the group count is known.
    backrefs: Vec<(usize, bool)>,
}

/// Placeholder for backreference `i` (index into `backrefs`); NUL never
/// appears in emitted text otherwise.
fn backref_placeholder(i: usize) -> String {
    format!("\u{0}{i}\u{0}")
}

impl Translator {
    fn new(pattern: &str, flags: u32) -> Self {
        Translator {
            chars: pattern.chars().map(u32::from).collect(),
            pos: 0,
            // Java: UNICODE_CHARACTER_CLASS implies UNICODE_CASE
            flags: if flags & UNICODE_CHARACTER_CLASS != 0 {
                flags | UNICODE_CASE
            } else {
                flags
            },
            groups_opened: 0,
            backrefs: Vec::new(),
        }
    }

    fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }

    fn peek(&self) -> Option<u32> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, k: usize) -> Option<u32> {
        self.chars.get(self.pos + k).copied()
    }

    fn next(&mut self) -> Option<u32> {
        let c = self.peek();
        if c.is_some() {
            self.pos += 1;
        }
        c
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(u32::from(c)) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    /// `COMMENTS` mode: skip whitespace and `#` comments.
    fn skip_comments(&mut self) {
        if !self.has(COMMENTS) {
            return;
        }
        loop {
            match self.peek() {
                Some(0x20 | 0x09 | 0x0A | 0x0B | 0x0C | 0x0D) => self.pos += 1,
                Some(0x23) => {
                    while let Some(c) = self.next() {
                        if self.is_line_terminator(c) {
                            break;
                        }
                    }
                }
                _ => return,
            }
        }
    }

    fn is_line_terminator(&self, c: u32) -> bool {
        if self.has(UNIX_LINES) {
            c == 0x0A
        } else {
            matches!(c, 0x0A | 0x0D | 0x85 | 0x2028 | 0x2029)
        }
    }

    fn translate(mut self) -> Result<String, String> {
        let mut out = String::new();
        // flags saved at each open group
        let mut stack: Vec<u32> = Vec::new();
        loop {
            self.skip_comments();
            let Some(c) = self.next() else {
                break;
            };
            match char::from_u32(c).unwrap_or('\u{FFFD}') {
                '(' => out.push_str(&self.open_group(&mut stack)?),
                ')' => {
                    let saved = stack.pop().ok_or("Unmatched closing ')'")?;
                    self.flags = saved;
                    out.push(')');
                }
                '|' => out.push('|'),
                '[' => out.push_str(&emit_set(&self.class_open()?)),
                '.' => out.push_str(&emit_set(&self.dot())),
                '^' => out.push_str(&self.caret()),
                '$' => out.push_str(&self.dollar(self.has(MULTILINE))),
                '\\' => match self.escape(false)? {
                    Escape::Char(c) => out.push_str(&emit_set(&self.literal(c))),
                    Escape::Class(s) => out.push_str(&emit_set(&s)),
                    Escape::Raw(r) => out.push_str(&r),
                    Escape::Quote(cs) => {
                        for c in cs {
                            out.push_str(&emit_set(&self.literal(c)));
                        }
                    }
                },
                '*' | '+' | '?' => {
                    out.push(char::from_u32(c).expect("ascii"));
                    self.quantifier_suffix(&mut out);
                }
                '{' => {
                    out.push_str(&self.repetition()?);
                    self.quantifier_suffix(&mut out);
                }
                _ => out.push_str(&emit_set(&self.literal(c))),
            }
        }
        if !stack.is_empty() {
            return Err("Unclosed group".into());
        }
        for (i, &(n, ci)) in self.backrefs.iter().enumerate() {
            // Java compiles a reference to a missing group; it never matches
            let text = if n > self.groups_opened {
                r"[^\x{0}-\x{10FFFF}]".to_string()
            } else if ci {
                format!(r"(?i:\{n})")
            } else {
                format!(r"(?:\{n})")
            };
            out = out.replace(&backref_placeholder(i), &text);
        }
        Ok(format!(r"\A(?:{out})"))
    }

    fn quantifier_suffix(&mut self, out: &mut String) {
        if self.eat('?') {
            out.push('?');
        } else if self.eat('+') {
            out.push('+');
        }
    }

    /// `{n}`, `{n,}`, `{n,m}` (the `{` consumed).
    fn repetition(&mut self) -> Result<String, String> {
        let illegal = || "Illegal repetition".to_string();
        let mut text = String::from("{");
        let digits = |t: &mut Self, text: &mut String| {
            let mut any = false;
            while let Some(c @ 0x30..=0x39) = t.peek() {
                text.push(char::from_u32(c).expect("digit"));
                t.pos += 1;
                any = true;
            }
            any
        };
        if !digits(self, &mut text) {
            return Err(illegal());
        }
        let min: u64 = text[1..].parse().map_err(|_| illegal())?;
        if self.eat(',') {
            text.push(',');
            let start = text.len();
            if digits(self, &mut text) {
                let max: u64 = text[start..].parse().map_err(|_| illegal())?;
                if max < min {
                    return Err("Illegal repetition range".into());
                }
            }
        }
        if !self.eat('}') {
            return Err("Unclosed counted closure".into());
        }
        text.push('}');
        Ok(text)
    }

    fn open_group(&mut self, stack: &mut Vec<u32>) -> Result<String, String> {
        stack.push(self.flags);
        if !self.eat('?') {
            self.groups_opened += 1;
            return Ok("(".into());
        }
        let c = self.next().ok_or("Unknown group type")?;
        Ok(match char::from_u32(c).unwrap_or('\u{FFFD}') {
            ':' => "(?:".into(),
            '=' => "(?=".into(),
            '!' => "(?!".into(),
            '>' => "(?>".into(),
            '<' => {
                if self.eat('=') {
                    "(?<=".into()
                } else if self.eat('!') {
                    "(?<!".into()
                } else {
                    let name = self.group_name()?;
                    self.groups_opened += 1;
                    format!("(?P<{name}>")
                }
            }
            _ => {
                self.pos -= 1;
                // inline flags: (?idmsuxU-idmsuxU) or (?...:X)
                let mut on = true;
                loop {
                    let c = self.next().ok_or("Unknown inline modifier")?;
                    let flag = match char::from_u32(c).unwrap_or('\u{FFFD}') {
                        'i' => CASE_INSENSITIVE,
                        'd' => UNIX_LINES,
                        'm' => MULTILINE,
                        's' => DOTALL,
                        'u' => UNICODE_CASE,
                        'x' => COMMENTS,
                        'U' => UNICODE_CHARACTER_CLASS | UNICODE_CASE,
                        '-' => {
                            on = false;
                            continue;
                        }
                        ')' => {
                            // the flags hold to the end of the enclosing group
                            stack.pop();
                            return Ok(String::new());
                        }
                        ':' => return Ok("(?:".into()),
                        _ => return Err("Unknown inline modifier".into()),
                    };
                    if on {
                        self.flags |= flag;
                    } else {
                        self.flags &= !flag;
                    }
                }
            }
        })
    }

    fn group_name(&mut self) -> Result<String, String> {
        let mut name = String::new();
        while let Some(c) = self.next() {
            if c == u32::from('>') {
                if name.is_empty() {
                    return Err("named capturing group has 0 length name".into());
                }
                return Ok(name);
            }
            let ch = char::from_u32(c).unwrap_or('\u{FFFD}');
            let ok = ch.is_ascii_alphabetic() || (!name.is_empty() && ch.is_ascii_digit());
            if !ok {
                return Err("named capturing group is missing trailing '>'".into());
            }
            name.push(ch);
        }
        Err("named capturing group is missing trailing '>'".into())
    }

    // ---- sets ----

    /// A literal char outside a class (Java `Single`/`Slice` nodes).
    fn literal(&self, c: u32) -> Set {
        if self.has(CASE_INSENSITIVE) {
            if self.has(UNICODE_CASE) {
                let fold = |x: u32| lang::to_lower_case(lang::to_upper_case(x));
                let lower = fold(c);
                return set_of(|x| x == lower || fold(x) == lower);
            }
            let lower = ascii_lower(c);
            return set_of(|x| x == lower || ascii_lower(x) == lower);
        }
        set_of(|x| x == c)
    }

    /// A single char inside a class (Java `bitsOrSingle`).
    fn class_single(&self, c: u32) -> Set {
        let ci = self.has(CASE_INSENSITIVE);
        let uc = self.has(UNICODE_CASE);
        let special = [0xFF, 0xB5, 0x49, 0x69, 0x53, 0x73, 0x4B, 0x6B, 0xC5, 0xE5];
        if c < 256 && !(ci && uc && special.contains(&c)) {
            let mut members = vec![c];
            if ci {
                if c < 0x80 {
                    members.extend([ascii_upper(c), ascii_lower(c)]);
                } else if uc {
                    members.extend([lang::to_lower_case(c), lang::to_upper_case(c)]);
                }
            }
            return of_chars(&members);
        }
        if ci && uc {
            let upper = lang::to_upper_case(c);
            let lower = lang::to_lower_case(upper);
            if upper != lower {
                return set_of(|x| {
                    x == lower || lower == lang::to_lower_case(lang::to_upper_case(x))
                });
            }
        } else if ci && is_ascii_alpha(c) {
            return of_chars(&[ascii_lower(c), ascii_upper(c)]);
        }
        set_of(|x| x == c)
    }

    /// `lo-hi` inside a class (Java `Range`/`CIRange`/`CIRangeU`).
    fn class_range(&self, lo: u32, hi: u32) -> Set {
        let in_range = |x: u32| (lo..=hi).contains(&x);
        if !self.has(CASE_INSENSITIVE) {
            return set_of(in_range);
        }
        if self.has(UNICODE_CASE) {
            return set_of(|x| {
                let up = lang::to_upper_case(x);
                in_range(x) || in_range(up) || in_range(lang::to_lower_case(up))
            });
        }
        set_of(|x| {
            in_range(x) || (x < 0x80 && (in_range(ascii_upper(x)) || in_range(ascii_lower(x))))
        })
    }

    fn dot(&self) -> Set {
        if self.has(DOTALL) {
            [true; 256]
        } else {
            set_of(|c| !self.is_line_terminator(c))
        }
    }

    fn word(&self) -> Set {
        if self.has(UNICODE_CHARACTER_CLASS) {
            unicode_word()
        } else {
            ascii_word()
        }
    }

    /// `[` consumed: a whole class including its `]`.
    fn class_open(&mut self) -> Result<Set, String> {
        let negated = self.eat('^');
        let body = self.class_body()?.unwrap_or(EMPTY);
        self.pos += 1; // the ']'
        Ok(if negated { complement(&body) } else { body })
    }

    /// Items up to (not including) the closing `]`.
    fn class_body(&mut self) -> Result<Option<Set>, String> {
        let mut acc: Option<Set> = None;
        loop {
            self.skip_comments();
            let c = self.peek().ok_or("Unclosed character class")?;
            if c == u32::from('[') {
                self.pos += 1;
                let s = self.class_open()?;
                acc = Some(acc.map_or(s, |a| union(&a, &s)));
            } else if c == u32::from('&') && self.peek_at(1) == Some(u32::from('&')) {
                self.pos += 2;
                let mut right: Option<Set> = None;
                // Java: nested classes union into the right operand; any
                // other item starts a sub-class that runs to the ']' and
                // replaces what was collected so far
                loop {
                    self.skip_comments();
                    match self.peek() {
                        None => return Err("Unclosed character class".into()),
                        Some(0x5D | 0x26) => break,
                        Some(0x5B) => {
                            self.pos += 1;
                            let s = self.class_open()?;
                            right = Some(right.map_or(s, |r| union(&r, &s)));
                        }
                        Some(_) => right = self.class_body()?,
                    }
                }
                acc = Some(match (acc, right) {
                    (None, None) => return Err("Bad class syntax".into()),
                    (None, Some(r)) => r,
                    (Some(a), None) => a,
                    (Some(a), Some(r)) => intersect(&a, &r),
                });
            } else if c == u32::from(']') && acc.is_some() {
                return Ok(acc);
            } else {
                // a ']' first in the class is a literal
                let s = self.class_item()?;
                acc = Some(acc.map_or(s, |a| union(&a, &s)));
            }
        }
    }

    /// One char, range, or class escape inside a class.
    fn class_item(&mut self) -> Result<Set, String> {
        let first = if self.eat('\\') {
            match self.escape(true)? {
                Escape::Char(c) => c,
                Escape::Class(s) => return Ok(s),
                Escape::Raw(_) | Escape::Quote(_) => {
                    return Err("Illegal/unsupported escape sequence".into());
                }
            }
        } else {
            self.next().ok_or("Unclosed character class")?
        };
        if self.peek() == Some(u32::from('-')) {
            match self.peek_at(1) {
                Some(0x5B) | Some(0x5D) | None => {}
                Some(_) => {
                    self.pos += 1;
                    let last = if self.eat('\\') {
                        match self.escape(true)? {
                            Escape::Char(c) => c,
                            _ => return Err("Illegal character range".into()),
                        }
                    } else {
                        self.next().ok_or("Unclosed character class")?
                    };
                    if last < first {
                        return Err("Illegal character range".into());
                    }
                    return Ok(self.class_range(first, last));
                }
            }
        }
        Ok(self.class_single(first))
    }

    // ---- escapes ----

    /// After a `\`.
    fn escape(&mut self, in_class: bool) -> Result<Escape, String> {
        let illegal = || "Illegal/unsupported escape sequence".to_string();
        let c = self.next().ok_or("Unexpected internal error")?;
        let ch = char::from_u32(c).unwrap_or('\u{FFFD}');
        let anchor = |raw: String| -> Result<Escape, String> {
            if in_class {
                Err(illegal())
            } else {
                Ok(Escape::Raw(raw))
            }
        };
        Ok(match ch {
            '0' => Escape::Char(self.octal()?),
            '1'..='9' => {
                if in_class {
                    return Err(illegal());
                }
                let mut n = (c - 0x30) as usize;
                while let Some(d @ 0x30..=0x39) = self.peek() {
                    let candidate = n * 10 + (d - 0x30) as usize;
                    if candidate > self.groups_opened {
                        break;
                    }
                    n = candidate;
                    self.pos += 1;
                }
                self.backrefs.push((n, self.has(CASE_INSENSITIVE)));
                Escape::Raw(backref_placeholder(self.backrefs.len() - 1))
            }
            'A' | 'G' => anchor(r"\A".into())?,
            'z' => anchor(r"\z".into())?,
            'Z' => anchor(self.dollar(false))?,
            'b' => anchor(self.boundary(true))?,
            'B' => anchor(self.boundary(false))?,
            'R' => anchor(r"(?:\x{D}\x{A}|[\x{A}-\x{D}\x{F0085}])".into())?,
            'k' => {
                if in_class || !self.eat('<') {
                    return Err(illegal());
                }
                let name = self.group_name()?;
                let open = if self.has(CASE_INSENSITIVE) {
                    "(?i:"
                } else {
                    "(?:"
                };
                Escape::Raw(format!(r"{open}\k<{name}>)"))
            }
            'Q' => {
                if in_class {
                    return Err(illegal());
                }
                let mut quoted = Vec::new();
                while let Some(q) = self.next() {
                    if q == u32::from('\\') && self.peek() == Some(u32::from('E')) {
                        self.pos += 1;
                        break;
                    }
                    quoted.push(q);
                }
                Escape::Quote(quoted)
            }
            'd' => Escape::Class(self.digit_class()),
            'D' => Escape::Class(complement(&self.digit_class())),
            's' => Escape::Class(self.space_class()),
            'S' => Escape::Class(complement(&self.space_class())),
            'w' => Escape::Class(self.word()),
            'W' => Escape::Class(complement(&self.word())),
            'h' => Escape::Class(of_chars(&[0x20, 0x09, 0xA0])),
            'H' => Escape::Class(complement(&of_chars(&[0x20, 0x09, 0xA0]))),
            'v' => Escape::Class(of_chars(&[0x0A, 0x0B, 0x0C, 0x0D, 0x85])),
            'V' => Escape::Class(complement(&of_chars(&[0x0A, 0x0B, 0x0C, 0x0D, 0x85]))),
            'p' | 'P' => {
                let s = self.family()?;
                Escape::Class(if ch == 'P' { complement(&s) } else { s })
            }
            'a' => Escape::Char(0x07),
            'e' => Escape::Char(0x1B),
            'f' => Escape::Char(0x0C),
            'n' => Escape::Char(0x0A),
            'r' => Escape::Char(0x0D),
            't' => Escape::Char(0x09),
            'c' => Escape::Char(self.next().ok_or("Illegal control escape sequence")? ^ 64),
            'u' => Escape::Char(self.unicode_escape()?),
            'x' => Escape::Char(self.hex_escape()?),
            _ if ch.is_ascii_alphanumeric() => return Err(illegal()),
            _ => Escape::Char(c),
        })
    }

    fn octal(&mut self) -> Result<u32, String> {
        let oct = |c: Option<u32>| c.filter(|c| (0x30..=0x37).contains(c)).map(|c| c - 0x30);
        let n = oct(self.peek()).ok_or("Illegal octal escape sequence")?;
        self.pos += 1;
        let Some(m) = oct(self.peek()) else {
            return Ok(n);
        };
        self.pos += 1;
        if let Some(o) = oct(self.peek()) {
            if n <= 3 {
                self.pos += 1;
                return Ok(n * 64 + m * 8 + o);
            }
        }
        Ok(n * 8 + m)
    }

    fn hex_digits(&mut self, count: usize) -> Option<u32> {
        let mut v = 0;
        for _ in 0..count {
            let d = char::from_u32(self.peek()?)?.to_digit(16)?;
            self.pos += 1;
            v = v * 16 + d;
        }
        Some(v)
    }

    fn hex_escape(&mut self) -> Result<u32, String> {
        if self.eat('{') {
            let mut v: u32 = 0;
            let mut any = false;
            while let Some(d) = self
                .peek()
                .and_then(char::from_u32)
                .and_then(|c| c.to_digit(16))
            {
                self.pos += 1;
                v = v
                    .checked_mul(16)
                    .and_then(|v| v.checked_add(d))
                    .ok_or("Hexadecimal codepoint is too big")?;
                any = true;
            }
            if !any || !self.eat('}') || v > 0x10FFFF {
                return Err("Unclosed hexadecimal escape sequence".into());
            }
            return Ok(v);
        }
        self.hex_digits(2)
            .ok_or_else(|| "Illegal hexadecimal escape sequence".into())
    }

    fn unicode_escape(&mut self) -> Result<u32, String> {
        let err = || "Illegal Unicode escape sequence".to_string();
        let n = self.hex_digits(4).ok_or_else(err)?;
        if (0xD800..=0xDBFF).contains(&n)
            && self.peek() == Some(u32::from('\\'))
            && self.peek_at(1) == Some(u32::from('u'))
        {
            let save = self.pos;
            self.pos += 2;
            if let Some(low) = self.hex_digits(4).filter(|l| (0xDC00..=0xDFFF).contains(l)) {
                return Ok(0x10000 + ((n - 0xD800) << 10) + (low - 0xDC00));
            }
            self.pos = save;
        }
        Ok(n)
    }

    fn digit_class(&self) -> Set {
        if self.has(UNICODE_CHARACTER_CLASS) {
            unicode("Nd").expect("Nd")
        } else {
            ascii_range(&[(b'0', b'9')])
        }
    }

    fn space_class(&self) -> Set {
        if self.has(UNICODE_CHARACTER_CLASS) {
            unicode("White_Space").expect("White_Space")
        } else {
            of_chars(&[0x20, 0x09, 0x0A, 0x0B, 0x0C, 0x0D])
        }
    }

    /// `\p{name}` / `\pX` (the `p` consumed).
    fn family(&mut self) -> Result<Set, String> {
        let name = if self.eat('{') {
            let mut name = String::new();
            loop {
                let c = self.next().ok_or("Unclosed character family")?;
                if c == u32::from('}') {
                    break;
                }
                name.push(char::from_u32(c).unwrap_or('\u{FFFD}'));
            }
            if name.is_empty() {
                return Err("Empty character family".into());
            }
            name
        } else {
            let c = self.next().ok_or("Illegal character family")?;
            char::from_u32(c).unwrap_or('\u{FFFD}').to_string()
        };
        property(
            &name,
            self.has(CASE_INSENSITIVE),
            self.has(UNICODE_CHARACTER_CLASS),
        )
        .ok_or_else(|| format!("Unknown character property name {{{name}}}"))
    }

    // ---- anchors ----

    fn caret(&self) -> String {
        if !self.has(MULTILINE) {
            return r"\A".into();
        }
        // Java never matches a multiline ^ at the end of input
        if self.has(UNIX_LINES) {
            r"(?!\z)(?:\A|(?<=\x{A}))".into()
        } else {
            r"(?!\z)(?:\A|(?<=[\x{A}\x{F0085}])|(?<=\x{D})(?!\x{A}))".into()
        }
    }

    fn dollar(&self, multiline: bool) -> String {
        match (self.has(UNIX_LINES), multiline) {
            (true, true) => r"(?:\z|(?=\x{A}))".into(),
            (true, false) => r"(?:\z|(?=\x{A}\z))".into(),
            (false, true) => r"(?:\z|(?=[\x{D}\x{F0085}])|(?<!\x{D})(?=\x{A}))".into(),
            (false, false) => {
                r"(?:\z|(?=\x{D}\x{A}\z)|(?=[\x{D}\x{F0085}]\z)|(?<!\x{D})(?=\x{A}\z))".into()
            }
        }
    }

    fn boundary(&self, at: bool) -> String {
        let w = emit_set(&self.word());
        if at {
            format!("(?:(?<={w})(?!{w})|(?<!{w})(?={w}))")
        } else {
            format!("(?:(?<={w})(?={w})|(?<!{w})(?!{w}))")
        }
    }
}

/// Java's `\p{...}` resolution, over Latin-1.
fn property(name: &str, ci: bool, unicode_classes: bool) -> Option<Set> {
    if let Some((key, value)) = name.split_once('=') {
        return match key {
            "sc" | "script" => script(value),
            "blk" | "block" => Some(block(value)),
            "gc" | "general_category" => java_property(value, ci),
            _ => None,
        };
    }
    if let Some(block_name) = name.strip_prefix("In") {
        return Some(block(block_name));
    }
    if let Some(rest) = name.strip_prefix("Is") {
        return binary_property(rest, ci)
            .or_else(|| java_property(rest, ci))
            .or_else(|| script(rest));
    }
    if unicode_classes {
        if let Some(s) = posix_unicode(name, ci) {
            return Some(s);
        }
    }
    java_property(name, ci)
}

fn script(name: &str) -> Option<Set> {
    unicode(&format!("Script={name}"))
}

/// Only the two Latin-1 blocks can hold matched text; any other block name
/// is an empty set (Java rejects unknown block names).
fn block(name: &str) -> Set {
    let norm: String = name
        .chars()
        .filter(|c| !matches!(c, ' ' | '_' | '-'))
        .flat_map(char::to_lowercase)
        .collect();
    match norm.as_str() {
        "basiclatin" => set_of(|c| c < 0x80),
        "latin1supplement" | "latin1" => set_of(|c| c >= 0x80),
        _ => EMPTY,
    }
}

fn cased_or(ci: bool, prop: &str) -> Option<Set> {
    if ci { Some(cased()) } else { unicode(prop) }
}

fn graph_unicode() -> Set {
    complement(&unicode_all(&["White_Space", "Cc", "Cs", "Cn"]))
}

/// `CharPredicates.forUnicodeProperty` (the `\p{IsXxx}` binary properties).
fn binary_property(name: &str, ci: bool) -> Option<Set> {
    let upper = name.to_ascii_uppercase();
    Some(match upper.as_str() {
        "ALPHABETIC" => unicode("Alphabetic")?,
        "ASSIGNED" => unicode("Assigned")?,
        "CONTROL" => unicode("Cc")?,
        "EMOJI" => unicode("Emoji")?,
        "EMOJI_PRESENTATION" => unicode("Emoji_Presentation")?,
        "EMOJI_MODIFIER" => unicode("Emoji_Modifier")?,
        "EMOJI_MODIFIER_BASE" => unicode("Emoji_Modifier_Base")?,
        "EMOJI_COMPONENT" => unicode("Emoji_Component")?,
        "EXTENDED_PICTOGRAPHIC" => unicode("Extended_Pictographic")?,
        "HEXDIGIT" | "HEX_DIGIT" => unicode("Hex_Digit")?,
        "IDEOGRAPHIC" => unicode("Ideographic")?,
        "JOINCONTROL" | "JOIN_CONTROL" => unicode("Join_Control")?,
        "LETTER" => unicode("L")?,
        "LOWERCASE" => cased_or(ci, "Lowercase")?,
        "UPPERCASE" => cased_or(ci, "Uppercase")?,
        "TITLECASE" => cased_or(ci, "Lt")?,
        "NONCHARACTERCODEPOINT" | "NONCHARACTER_CODE_POINT" => unicode("Noncharacter_Code_Point")?,
        "PUNCTUATION" => unicode("P")?,
        "WHITESPACE" | "WHITE_SPACE" => unicode("White_Space")?,
        "WORD" => unicode_word(),
        "ALNUM" => unicode_all(&["Alphabetic", "Nd"]),
        "BLANK" => union(&unicode("Zs")?, &of_chars(&[0x09])),
        "GRAPH" => graph_unicode(),
        "PRINT" => {
            let blank = union(&unicode("Zs")?, &of_chars(&[0x09]));
            intersect(
                &union(&graph_unicode(), &blank),
                &complement(&unicode("Cc")?),
            )
        }
        _ => return None,
    })
}

/// POSIX names under `UNICODE_CHARACTER_CLASS`.
fn posix_unicode(name: &str, ci: bool) -> Option<Set> {
    let upper = name.to_ascii_uppercase();
    Some(match upper.as_str() {
        "ALPHA" => unicode("Alphabetic")?,
        "LOWER" => cased_or(ci, "Lowercase")?,
        "UPPER" => cased_or(ci, "Uppercase")?,
        "SPACE" => unicode("White_Space")?,
        "PUNCT" => unicode("P")?,
        "XDIGIT" => unicode_all(&["Nd", "Hex_Digit"]),
        "ALNUM" => unicode_all(&["Alphabetic", "Nd"]),
        "CNTRL" => unicode("Cc")?,
        "DIGIT" => unicode("Nd")?,
        "BLANK" | "GRAPH" | "PRINT" | "WORD" => binary_property(&upper, ci)?,
        _ => return None,
    })
}

/// `CharPredicates.forProperty`: categories, ASCII POSIX classes and the
/// `java*` `Character` predicates.
fn java_property(name: &str, ci: bool) -> Option<Set> {
    static ASCII_PUNCT: OnceLock<Set> = OnceLock::new();
    let punct = || {
        *ASCII_PUNCT
            .get_or_init(|| ascii_range(&[(b'!', b'/'), (b':', b'@'), (b'[', b'`'), (b'{', b'~')]))
    };
    let alnum = || ascii_range(&[(b'a', b'z'), (b'A', b'Z'), (b'0', b'9')]);
    let ignorable = || {
        union(
            &ascii_range(&[(0x00, 0x08), (0x0E, 0x1B), (0x7F, 0x9F)]),
            &unicode("Cf").expect("Cf"),
        )
    };
    Some(match name {
        "Lu" | "Ll" | "Lt" if ci => cased(),
        "Cn" | "Lu" | "Ll" | "Lt" | "Lm" | "Lo" | "Mn" | "Me" | "Mc" | "Nd" | "Nl" | "No"
        | "Zs" | "Zl" | "Zp" | "Cc" | "Cf" | "Co" | "Cs" | "Pd" | "Ps" | "Pe" | "Pc" | "Po"
        | "Sm" | "Sc" | "Sk" | "So" | "Pi" | "Pf" | "L" | "M" | "N" | "Z" | "C" | "P" | "S"
        | "LC" => unicode(name)?,
        "LD" => unicode_all(&["L", "Nd"]),
        "L1" | "all" => [true; 256],
        "ASCII" => set_of(|c| c < 0x80),
        "Alnum" => alnum(),
        "Alpha" => ascii_range(&[(b'a', b'z'), (b'A', b'Z')]),
        "Blank" => of_chars(&[0x20, 0x09]),
        "Cntrl" => ascii_range(&[(0x00, 0x1F), (0x7F, 0x7F)]),
        "Digit" => ascii_range(&[(b'0', b'9')]),
        "Graph" => union(&alnum(), &punct()),
        "Lower" if ci => ascii_range(&[(b'a', b'z'), (b'A', b'Z')]),
        "Upper" if ci => ascii_range(&[(b'a', b'z'), (b'A', b'Z')]),
        "Lower" => ascii_range(&[(b'a', b'z')]),
        "Upper" => ascii_range(&[(b'A', b'Z')]),
        "Print" => union(&union(&alnum(), &punct()), &of_chars(&[0x20])),
        "Punct" => punct(),
        "Space" => of_chars(&[0x20, 0x09, 0x0A, 0x0B, 0x0C, 0x0D]),
        "XDigit" => ascii_range(&[(b'0', b'9'), (b'a', b'f'), (b'A', b'F')]),
        "javaLowerCase" => cased_or(ci, "Lowercase")?,
        "javaUpperCase" => cased_or(ci, "Uppercase")?,
        "javaTitleCase" => cased_or(ci, "Lt")?,
        "javaAlphabetic" => unicode("Alphabetic")?,
        "javaIdeographic" => unicode("Ideographic")?,
        "javaDigit" => unicode("Nd")?,
        "javaDefined" => unicode("Assigned")?,
        "javaLetter" => unicode("L")?,
        "javaLetterOrDigit" => unicode_all(&["L", "Nd"]),
        "javaSpaceChar" => unicode_all(&["Zs", "Zl", "Zp"]),
        "javaWhitespace" => {
            let separators = unicode_all(&["Zs", "Zl", "Zp"]);
            let breaking = intersect(&separators, &complement(&of_chars(&[0xA0])));
            union(&breaking, &ascii_range(&[(0x09, 0x0D), (0x1C, 0x1F)]))
        }
        "javaISOControl" => ascii_range(&[(0x00, 0x1F), (0x7F, 0x9F)]),
        "javaMirrored" => unicode("Bidi_Mirrored")?,
        "javaIdentifierIgnorable" => ignorable(),
        "javaJavaIdentifierStart" => unicode_all(&["L", "Nl", "Sc", "Pc"]),
        "javaJavaIdentifierPart" => union(
            &unicode_all(&["L", "Sc", "Pc", "Nd", "Nl", "Mc", "Mn"]),
            &ignorable(),
        ),
        "javaUnicodeIdentifierStart" => unicode("ID_Start")?,
        "javaUnicodeIdentifierPart" => union(&unicode("ID_Continue")?, &ignorable()),
        _ => return None,
    })
}
