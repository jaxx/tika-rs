// SPDX-License-Identifier: Apache-2.0

//! `java.util.regex` semantics on fancy-regex, for patterns that are data
//! (Tika's mime types, configuration, users), in two domains:
//!
//! - [`Latin1Regex`] over ISO-8859-1 text (what `MagicDetector` does: bytes
//!   decoded as Latin-1, then `Matcher.region` + `lookingAt`);
//! - [`JavaRegex`] over Unicode `str` text (`Pattern.matcher(text)` with
//!   `find`, `matches`, `lookingAt`).
//!
//! fancy-regex supplies the structure Java has and the `regex` crate lacks
//! (backreferences, lookaround, atomic groups, possessive quantifiers). Its
//! Unicode-aware classes, case folding and line terminators differ from
//! Java's, so they are never used directly:
//!
//! - every Java class, class escape, `.`, and literal (with Java's
//!   case-insensitive rules) is resolved here to an explicit set of code
//!   points within the domain, and emitted as a class;
//! - for Latin-1 the text maps bytes `0x80..=0xFF` to private-use code
//!   points (`MAP_BASE + b`), which have no case and belong to no Unicode
//!   class, and sets are emitted in mapped code points;
//! - `^`, `$`, `\Z`, `\b`, `\B`, `\R` become lookaround constructions with
//!   Java's line-terminator and word rules.
//!
//! Unicode properties come from `regex-syntax`'s tables, blocks from the
//! JDK's (`unicode_blocks`), case mappings from `java::lang`; where the
//! Unicode versions differ, so may the sets.

use std::collections::HashMap;
use std::fmt;
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};

use crate::java::lang;
use crate::java::unicode_blocks;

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

/// Where bytes `0x80..=0xFF` live in the matched Latin-1 text.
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

fn compile_error(pattern: &str) -> impl Fn(String) -> PatternSyntaxError + '_ {
    move |description| PatternSyntaxError {
        description,
        pattern: pattern.to_string(),
    }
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
        let err = compile_error(pattern);
        let translated = Translator::new(pattern, flags, Domain::Latin1)
            .translate()
            .map_err(&err)?;
        let regex = fancy_regex::Regex::new(&format!(r"\A(?:{translated})"))
            .map_err(|e| err(e.to_string()))?;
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
        // the match runs on the region's slice, which gives Java's default
        // opaque, anchoring region bounds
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

/// A compiled Java pattern for Unicode text: `Pattern.compile(pattern,
/// flags)`. Offsets are byte offsets into the `str` (Java's are UTF-16
/// indices). A match that exceeds fancy-regex's backtracking limit counts
/// as no match (Java has no limit) and is logged.
pub struct JavaRegex {
    pattern: String,
    translated: String,
    find: fancy_regex::Regex,
    matches: OnceLock<fancy_regex::Regex>,
    looking_at: OnceLock<fancy_regex::Regex>,
}

impl fmt::Debug for JavaRegex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("JavaRegex").field(&self.pattern).finish()
    }
}

impl JavaRegex {
    /// `Pattern.compile(pattern, flags)`.
    pub fn compile(pattern: &str, flags: u32) -> Result<Self, PatternSyntaxError> {
        let err = compile_error(pattern);
        let translated = Translator::new(pattern, flags, Domain::Unicode)
            .translate()
            .map_err(&err)?;
        let find = fancy_regex::Regex::new(&format!("(?:{translated})"))
            .map_err(|e| err(e.to_string()))?;
        Ok(JavaRegex {
            pattern: pattern.to_string(),
            translated,
            find,
            matches: OnceLock::new(),
            looking_at: OnceLock::new(),
        })
    }

    /// `Pattern.compile(pattern)`.
    pub fn new(pattern: &str) -> Result<Self, PatternSyntaxError> {
        Self::compile(pattern, 0)
    }

    pub fn pattern(&self) -> &str {
        &self.pattern
    }

    /// `matcher(text).find()`: the first match.
    pub fn find<'t>(&self, text: &'t str) -> Option<JavaMatch<'t>> {
        self.find_at(text, 0)
    }

    /// `matcher(text).find(start)`: the first match at or after byte
    /// `start`, which must be a char boundary (lookbehind still sees the
    /// text before it, as in Java).
    pub fn find_at<'t>(&self, text: &'t str, start: usize) -> Option<JavaMatch<'t>> {
        match self.find.captures_from_pos(text, start) {
            Ok(captures) => captures.map(|captures| JavaMatch { captures }),
            Err(e) => {
                log::warn!("regex {:?} gave up: {e}", self.pattern);
                None
            }
        }
    }

    /// `matcher(text).matches()`: the whole text.
    pub fn matches(&self, text: &str) -> bool {
        self.run(&self.matches, r"\A(?:", r")\z", text)
    }

    /// `matcher(text).matches()` and then its groups: the match of the
    /// whole text, if it matches.
    pub fn matches_captures<'t>(&self, text: &'t str) -> Option<JavaMatch<'t>> {
        let regex = self.matches.get_or_init(|| {
            fancy_regex::Regex::new(&format!(r"\A(?:{})\z", self.translated))
                .expect("compiled once already")
        });
        match regex.captures(text) {
            Ok(captures) => captures.map(|captures| JavaMatch { captures }),
            Err(e) => {
                log::warn!("regex {:?} gave up: {e}", self.pattern);
                None
            }
        }
    }

    /// `matcher(text).lookingAt()`: a prefix of the text.
    pub fn looking_at(&self, text: &str) -> bool {
        self.run(&self.looking_at, r"\A(?:", ")", text)
    }

    fn run(
        &self,
        cell: &OnceLock<fancy_regex::Regex>,
        open: &str,
        close: &str,
        text: &str,
    ) -> bool {
        let regex = cell.get_or_init(|| {
            fancy_regex::Regex::new(&format!("{open}{}{close}", self.translated))
                .expect("compiled once already")
        });
        match regex.is_match(text) {
            Ok(m) => m,
            Err(e) => {
                log::warn!("regex {:?} gave up: {e}", self.pattern);
                false
            }
        }
    }
}

/// A [`JavaRegex`] match and its groups.
#[derive(Debug)]
pub struct JavaMatch<'t> {
    captures: fancy_regex::Captures<'t, str>,
}

impl<'t> JavaMatch<'t> {
    /// `group()`.
    pub fn as_str(&self) -> &'t str {
        self.group(0).expect("group 0")
    }

    /// `start()`, a byte offset.
    pub fn start(&self) -> usize {
        self.captures.get(0).expect("group 0").start()
    }

    /// `end()`, a byte offset.
    pub fn end(&self) -> usize {
        self.captures.get(0).expect("group 0").end()
    }

    /// `group(i)`: `None` for a group that did not take part (Java `null`).
    /// Panics on a group number the pattern does not have (Java's
    /// `IndexOutOfBoundsException`).
    pub fn group(&self, i: usize) -> Option<&'t str> {
        assert!(i < self.captures.len(), "No group {i}");
        self.captures.get(i).map(|m| m.as_str())
    }

    /// `group(name)`. Panics on a name the pattern does not have (Java's
    /// `IllegalArgumentException`).
    pub fn name(&self, name: &str) -> Option<&'t str> {
        self.captures.name(name).map(|m| m.as_str())
    }

    /// `groupCount()`.
    pub fn group_count(&self) -> usize {
        self.captures.len() - 1
    }
}

// ---- code point sets ----

/// A set of code points: sorted, disjoint, non-adjacent inclusive ranges.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Set(Vec<(u32, u32)>);

impl Set {
    fn empty() -> Self {
        Set(Vec::new())
    }

    fn range(lo: u32, hi: u32) -> Self {
        Set(vec![(lo, hi)])
    }

    fn of(chars: &[u32]) -> Self {
        Self::from_ranges(chars.iter().map(|&c| (c, c)))
    }

    fn ascii(ranges: &[(u8, u8)]) -> Self {
        Self::from_ranges(
            ranges
                .iter()
                .map(|&(lo, hi)| (u32::from(lo), u32::from(hi))),
        )
    }

    fn from_ranges(ranges: impl IntoIterator<Item = (u32, u32)>) -> Self {
        let mut v: Vec<(u32, u32)> = ranges.into_iter().filter(|(lo, hi)| lo <= hi).collect();
        v.sort_unstable();
        let mut out: Vec<(u32, u32)> = Vec::with_capacity(v.len());
        for (lo, hi) in v {
            match out.last_mut() {
                Some(last) if lo <= last.1.saturating_add(1) => last.1 = last.1.max(hi),
                _ => out.push((lo, hi)),
            }
        }
        Set(out)
    }

    fn union(&self, other: &Set) -> Set {
        Self::from_ranges(self.0.iter().chain(&other.0).copied())
    }

    fn intersect(&self, other: &Set) -> Set {
        let mut out = Vec::new();
        let (mut i, mut j) = (0, 0);
        while i < self.0.len() && j < other.0.len() {
            let (a, b) = (self.0[i], other.0[j]);
            let lo = a.0.max(b.0);
            let hi = a.1.min(b.1);
            if lo <= hi {
                out.push((lo, hi));
            }
            if a.1 < b.1 {
                i += 1;
            } else {
                j += 1;
            }
        }
        Set(out)
    }

    /// The code points of `universe` not in `self`.
    fn minus_from(&self, universe: &Set) -> Set {
        let mut gaps = Vec::new();
        let mut next = 0u32;
        for &(lo, hi) in &self.0 {
            if lo > next {
                gaps.push((next, lo - 1));
            }
            next = hi.saturating_add(1);
        }
        if next <= 0x10FFFF {
            gaps.push((next, 0x10FFFF));
        }
        Set(gaps).intersect(universe)
    }

    fn contains(&self, c: u32) -> bool {
        self.0
            .binary_search_by(|&(lo, hi)| {
                if hi < c {
                    std::cmp::Ordering::Less
                } else if lo > c {
                    std::cmp::Ordering::Greater
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .is_ok()
    }
}

/// Which text the pattern runs over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Domain {
    /// Bytes as ISO-8859-1, `0x80..=0xFF` mapped to `MAP_BASE + b`.
    Latin1,
    /// Unicode scalar values (a `str` holds no surrogates).
    Unicode,
}

static LATIN1_UNIVERSE: LazyLock<Set> = LazyLock::new(|| Set::range(0, 0xFF));
static UNICODE_UNIVERSE: LazyLock<Set> =
    LazyLock::new(|| Set(vec![(0, 0xD7FF), (0xE000, 0x10FFFF)]));

impl Domain {
    fn universe(self) -> &'static Set {
        match self {
            Domain::Latin1 => &LATIN1_UNIVERSE,
            Domain::Unicode => &UNICODE_UNIVERSE,
        }
    }

    /// The text's code point for `c`.
    fn emitted(self, c: u32) -> u32 {
        match self {
            Domain::Latin1 => u32::from(map_char(c)),
            Domain::Unicode => c,
        }
    }

    /// The regex text for `set` (clipped to the domain).
    fn emit(self, set: &Set) -> String {
        let set = set.intersect(self.universe());
        let esc = |c: u32| format!(r"\x{{{:X}}}", self.emitted(c));
        if set.0.is_empty() {
            return r"[^\x{0}-\x{10FFFF}]".to_string();
        }
        if set.0.len() == 1 && set.0[0].0 == set.0[0].1 {
            return esc(set.0[0].0);
        }
        let mut out = String::from("[");
        for &(lo, hi) in &set.0 {
            // the Latin-1 mapping is contiguous on each side of 0x80
            let pieces: &[(u32, u32)] = if self == Domain::Latin1 && lo < 0x80 && hi >= 0x80 {
                &[(lo, 0x7F), (0x80, hi)]
            } else {
                &[(lo, hi)]
            };
            for &(a, b) in pieces {
                out.push_str(&esc(a));
                if b > a {
                    out.push('-');
                    out.push_str(&esc(b));
                }
            }
        }
        out.push(']');
        out
    }
}

/// The members of the Unicode property `\p{prop}` (regex-syntax names).
fn unicode(prop: &str) -> Option<Set> {
    static CACHE: LazyLock<Mutex<HashMap<String, Option<Set>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    cache
        .entry(prop.to_string())
        .or_insert_with(|| {
            use regex_syntax::hir::{Class, HirKind};
            let hir = regex_syntax::Parser::new()
                .parse(&format!(r"\p{{{prop}}}"))
                .ok()?;
            match hir.kind() {
                HirKind::Class(Class::Unicode(class)) => Some(Set::from_ranges(
                    class
                        .ranges()
                        .iter()
                        .map(|r| (u32::from(r.start()), u32::from(r.end()))),
                )),
                // regex-syntax simplifies: an empty class (`Cs`, whose
                // surrogates no `str` holds) is an empty byte class, a
                // one-char class (`Zl`) a literal
                HirKind::Class(Class::Bytes(class)) if class.ranges().is_empty() => {
                    Some(Set::empty())
                }
                HirKind::Literal(lit) => {
                    let s = std::str::from_utf8(&lit.0).ok()?;
                    let mut chars = s.chars();
                    match (chars.next(), chars.next()) {
                        (Some(c), None) => Some(Set::of(&[u32::from(c)])),
                        _ => None,
                    }
                }
                _ => None,
            }
        })
        .clone()
}

fn unicode_all(props: &[&str]) -> Set {
    props.iter().fold(Set::empty(), |acc, p| {
        acc.union(&unicode(p).expect("known property"))
    })
}

/// A code point whose Java case mapping is not the identity:
/// `toUpperCase(c)` and the fold `toLowerCase(toUpperCase(c))`.
struct CaseEntry {
    c: u32,
    upper: u32,
    fold: u32,
}

static CASES: LazyLock<Vec<CaseEntry>> = LazyLock::new(|| {
    (0..=0x10FFFFu32)
        .filter(|c| !(0xD800..=0xDFFF).contains(c))
        .filter_map(|c| {
            let upper = lang::to_upper_case(c);
            let fold = lang::to_lower_case(upper);
            (upper != c || fold != c).then_some(CaseEntry { c, upper, fold })
        })
        .collect()
});

/// `{x : x == key || fold(x) == key}`.
fn fold_class(key: u32) -> Set {
    let mut chars = vec![key];
    chars.extend(CASES.iter().filter(|e| e.fold == key).map(|e| e.c));
    Set::of(&chars)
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

fn ascii_word() -> Set {
    Set::ascii(&[(b'a', b'z'), (b'A', b'Z'), (b'0', b'9'), (b'_', b'_')])
}

fn unicode_word() -> Set {
    unicode_all(&["Alphabetic", "Mn", "Me", "Mc", "Nd", "Pc", "Join_Control"])
}

fn cased() -> Set {
    unicode_all(&["Lowercase", "Uppercase", "Lt"])
}

/// Java's line terminators (`\n` alone under `UNIX_LINES`).
fn line_terminators(unix: bool) -> Set {
    if unix {
        Set::of(&[0x0A])
    } else {
        Set::of(&[0x0A, 0x0D, 0x85, 0x2028, 0x2029])
    }
}

/// What a backslash escape stands for.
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
    domain: Domain,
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
    fn new(pattern: &str, flags: u32, domain: Domain) -> Self {
        Translator {
            chars: pattern.chars().map(u32::from).collect(),
            pos: 0,
            // Java: UNICODE_CHARACTER_CLASS implies UNICODE_CASE
            flags: if flags & UNICODE_CHARACTER_CLASS != 0 {
                flags | UNICODE_CASE
            } else {
                flags
            },
            domain,
            groups_opened: 0,
            backrefs: Vec::new(),
        }
    }

    fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }

    fn emit(&self, set: &Set) -> String {
        self.domain.emit(set)
    }

    fn complement(&self, set: &Set) -> Set {
        set.minus_from(self.domain.universe())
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
        line_terminators(self.has(UNIX_LINES)).contains(c)
    }

    /// The translated pattern, unanchored.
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
                '[' => {
                    let set = self.class_open()?;
                    out.push_str(&self.emit(&set));
                }
                '.' => out.push_str(&self.emit(&self.dot())),
                '^' => out.push_str(&self.caret()),
                '$' => out.push_str(&self.dollar(self.has(MULTILINE))),
                '\\' => match self.escape(false)? {
                    Escape::Char(c) => out.push_str(&self.emit(&self.literal(c))),
                    Escape::Class(s) => out.push_str(&self.emit(&s)),
                    Escape::Raw(r) => out.push_str(&r),
                    Escape::Quote(cs) => {
                        for c in cs {
                            out.push_str(&self.emit(&self.literal(c)));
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
                _ => out.push_str(&self.emit(&self.literal(c))),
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
        Ok(out)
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
                // Java `newSingle`: folded only when the cases differ (so
                // `ß`, its own upper case, does not match `ẞ`)
                let upper = lang::to_upper_case(c);
                let lower = lang::to_lower_case(upper);
                return if upper != lower {
                    fold_class(lower)
                } else {
                    Set::of(&[c])
                };
            }
            let lower = ascii_lower(c);
            return Set::of(&[lower, ascii_upper(lower)]);
        }
        Set::of(&[c])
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
            return Set::of(&members);
        }
        if ci && uc {
            let upper = lang::to_upper_case(c);
            let lower = lang::to_lower_case(upper);
            if upper != lower {
                return fold_class(lower);
            }
        } else if ci && is_ascii_alpha(c) {
            return Set::of(&[ascii_lower(c), ascii_upper(c)]);
        }
        Set::of(&[c])
    }

    /// `lo-hi` inside a class (Java `Range`/`CIRange`/`CIRangeU`).
    fn class_range(&self, lo: u32, hi: u32) -> Set {
        let range = Set::range(lo, hi);
        let in_range = |x: u32| (lo..=hi).contains(&x);
        if !self.has(CASE_INSENSITIVE) {
            return range;
        }
        if self.has(UNICODE_CASE) {
            // x matches if x, toUpperCase(x) or its lower case is in range
            let extra: Vec<u32> = CASES
                .iter()
                .filter(|e| in_range(e.upper) || in_range(e.fold))
                .map(|e| e.c)
                .collect();
            return range.union(&Set::of(&extra));
        }
        let extra: Vec<u32> = (0..0x80)
            .filter(|&x| in_range(ascii_upper(x)) || in_range(ascii_lower(x)))
            .collect();
        range.union(&Set::of(&extra))
    }

    fn dot(&self) -> Set {
        if self.has(DOTALL) {
            self.domain.universe().clone()
        } else {
            self.complement(&line_terminators(self.has(UNIX_LINES)))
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
        let body = self.class_body()?.unwrap_or_default();
        self.pos += 1; // the ']'
        Ok(if negated {
            self.complement(&body)
        } else {
            body
        })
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
                acc = Some(acc.map_or(s.clone(), |a| a.union(&s)));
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
                            right = Some(right.map_or(s.clone(), |r| r.union(&s)));
                        }
                        Some(_) => right = self.class_body()?,
                    }
                }
                acc = Some(match (acc, right) {
                    (None, None) => return Err("Bad class syntax".into()),
                    (None, Some(r)) => r,
                    (Some(a), None) => a,
                    (Some(a), Some(r)) => a.intersect(&r),
                });
            } else if c == u32::from(']') && acc.is_some() {
                return Ok(acc);
            } else {
                // a ']' first in the class is a literal
                let s = self.class_item()?;
                acc = Some(acc.map_or(s.clone(), |a| a.union(&s)));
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
            'R' => anchor(format!(
                r"(?:\x{{D}}\x{{A}}|{})",
                self.emit(&Set::of(&[0x0A, 0x0B, 0x0C, 0x0D, 0x85, 0x2028, 0x2029]))
            ))?,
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
            'D' => Escape::Class(self.complement(&self.digit_class())),
            's' => Escape::Class(self.space_class()),
            'S' => Escape::Class(self.complement(&self.space_class())),
            'w' => Escape::Class(self.word()),
            'W' => Escape::Class(self.complement(&self.word())),
            'h' => Escape::Class(horizontal_space()),
            'H' => Escape::Class(self.complement(&horizontal_space())),
            'v' => Escape::Class(vertical_space()),
            'V' => Escape::Class(self.complement(&vertical_space())),
            'p' | 'P' => {
                let s = self.family()?;
                Escape::Class(if ch == 'P' { self.complement(&s) } else { s })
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
            Set::ascii(&[(b'0', b'9')])
        }
    }

    fn space_class(&self) -> Set {
        if self.has(UNICODE_CHARACTER_CLASS) {
            unicode("White_Space").expect("White_Space")
        } else {
            Set::of(&[0x20, 0x09, 0x0A, 0x0B, 0x0C, 0x0D])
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
            self.domain,
        )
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
            let after = self.emit(&Set::of(&[0x0A, 0x85, 0x2028, 0x2029]));
            format!(r"(?!\z)(?:\A|(?<={after})|(?<=\x{{D}})(?!\x{{A}}))")
        }
    }

    fn dollar(&self, multiline: bool) -> String {
        if self.has(UNIX_LINES) {
            return if multiline {
                r"(?:\z|(?=\x{A}))".into()
            } else {
                r"(?:\z|(?=\x{A}\z))".into()
            };
        }
        // a terminator other than \n
        let other = self.emit(&Set::of(&[0x0D, 0x85, 0x2028, 0x2029]));
        if multiline {
            format!(r"(?:\z|(?={other})|(?<!\x{{D}})(?=\x{{A}}))")
        } else {
            format!(r"(?:\z|(?=\x{{D}}\x{{A}}\z)|(?={other}\z)|(?<!\x{{D}})(?=\x{{A}}\z))")
        }
    }

    fn boundary(&self, at: bool) -> String {
        let w = self.emit(&self.word());
        if at {
            format!("(?:(?<={w})(?!{w})|(?<!{w})(?={w}))")
        } else {
            format!("(?:(?<={w})(?={w})|(?<!{w})(?!{w}))")
        }
    }
}

/// Java `\h`.
fn horizontal_space() -> Set {
    Set::from_ranges([
        (0x20, 0x20),
        (0x09, 0x09),
        (0xA0, 0xA0),
        (0x1680, 0x1680),
        (0x180E, 0x180E),
        (0x2000, 0x200A),
        (0x202F, 0x202F),
        (0x205F, 0x205F),
        (0x3000, 0x3000),
    ])
}

/// Java `\v`.
fn vertical_space() -> Set {
    Set::from_ranges([(0x0A, 0x0D), (0x85, 0x85), (0x2028, 0x2029)])
}

/// Java's `\p{...}` resolution.
fn property(name: &str, ci: bool, unicode_classes: bool, domain: Domain) -> Result<Set, String> {
    let unknown = || format!("Unknown character property name {{{name}}}");
    if let Some((key, value)) = name.split_once('=') {
        return match key {
            "sc" | "script" => {
                script(value).ok_or_else(|| format!("Unknown character script name {{{value}}}"))
            }
            "blk" | "block" => block(value),
            "gc" | "general_category" => java_property(value, ci, domain)
                .ok_or_else(|| format!("Unknown Unicode property {{name={key}, value={value}}}")),
            _ => Err(format!(
                "Unknown Unicode property {{name={key}, value={value}}}"
            )),
        };
    }
    if let Some(block_name) = name.strip_prefix("In") {
        return block(block_name);
    }
    if let Some(rest) = name.strip_prefix("Is") {
        return binary_property(rest, ci)
            .or_else(|| java_property(rest, ci, domain))
            .or_else(|| script(rest))
            .ok_or_else(unknown);
    }
    if unicode_classes {
        if let Some(s) = posix_unicode(name, ci) {
            return Ok(s);
        }
    }
    java_property(name, ci, domain).ok_or_else(unknown)
}

fn script(name: &str) -> Option<Set> {
    unicode(&format!("Script={name}"))
}

/// `Character.UnicodeBlock.forName(name)`: upper-cased, then the JDK's
/// name table.
fn block(name: &str) -> Result<Set, String> {
    let key = name.to_uppercase();
    let constant = unicode_blocks::ALIASES
        .binary_search_by(|(alias, _)| (*alias).cmp(key.as_str()))
        .map(|i| unicode_blocks::ALIASES[i].1)
        .map_err(|_| format!("Unknown character block name {{{name}}}"))?;
    Ok(Set::from_ranges(
        unicode_blocks::RANGES
            .iter()
            .filter(|(_, _, block)| *block == constant)
            .map(|&(lo, hi, _)| (lo, hi)),
    ))
}

fn cased_or(ci: bool, prop: &str) -> Option<Set> {
    if ci { Some(cased()) } else { unicode(prop) }
}

fn graph_unicode() -> Set {
    unicode_all(&["White_Space", "Cc", "Cs", "Cn"]).minus_from(&Set::range(0, 0x10FFFF))
}

/// `CharPredicates.forUnicodeProperty` (the `\p{IsXxx}` binary properties).
fn binary_property(name: &str, ci: bool) -> Option<Set> {
    let upper = name.to_ascii_uppercase();
    let blank = || unicode("Zs").map(|zs| zs.union(&Set::of(&[0x09])));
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
        "BLANK" => blank()?,
        "GRAPH" => graph_unicode(),
        "PRINT" => graph_unicode()
            .union(&blank()?)
            .intersect(&unicode("Cc")?.minus_from(&Set::range(0, 0x10FFFF))),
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
fn java_property(name: &str, ci: bool, domain: Domain) -> Option<Set> {
    let punct = || Set::ascii(&[(b'!', b'/'), (b':', b'@'), (b'[', b'`'), (b'{', b'~')]);
    let alnum = || Set::ascii(&[(b'a', b'z'), (b'A', b'Z'), (b'0', b'9')]);
    let ignorable = || {
        Set::from_ranges([(0x00, 0x08), (0x0E, 0x1B), (0x7F, 0x9F)])
            .union(&unicode("Cf").expect("Cf"))
    };
    Some(match name {
        "Lu" | "Ll" | "Lt" if ci => cased(),
        "Cn" | "Lu" | "Ll" | "Lt" | "Lm" | "Lo" | "Mn" | "Me" | "Mc" | "Nd" | "Nl" | "No"
        | "Zs" | "Zl" | "Zp" | "Cc" | "Cf" | "Co" | "Cs" | "Pd" | "Ps" | "Pe" | "Pc" | "Po"
        | "Sm" | "Sc" | "Sk" | "So" | "Pi" | "Pf" | "L" | "M" | "N" | "Z" | "C" | "P" | "S"
        | "LC" => unicode(name)?,
        "LD" => unicode_all(&["L", "Nd"]),
        "L1" => Set::range(0, 0xFF),
        "all" => domain.universe().clone(),
        "ASCII" => Set::range(0, 0x7F),
        "Alnum" => alnum(),
        "Alpha" => Set::ascii(&[(b'a', b'z'), (b'A', b'Z')]),
        "Blank" => Set::of(&[0x20, 0x09]),
        "Cntrl" => Set::from_ranges([(0x00, 0x1F), (0x7F, 0x7F)]),
        "Digit" => Set::ascii(&[(b'0', b'9')]),
        "Graph" => alnum().union(&punct()),
        "Lower" if ci => Set::ascii(&[(b'a', b'z'), (b'A', b'Z')]),
        "Upper" if ci => Set::ascii(&[(b'a', b'z'), (b'A', b'Z')]),
        "Lower" => Set::ascii(&[(b'a', b'z')]),
        "Upper" => Set::ascii(&[(b'A', b'Z')]),
        "Print" => alnum().union(&punct()).union(&Set::of(&[0x20])),
        "Punct" => punct(),
        "Space" => Set::of(&[0x20, 0x09, 0x0A, 0x0B, 0x0C, 0x0D]),
        "XDigit" => Set::ascii(&[(b'0', b'9'), (b'a', b'f'), (b'A', b'F')]),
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
            // the non-breaking spaces are not whitespace
            let non_breaking = Set::of(&[0xA0, 0x2007, 0x202F]);
            let breaking = separators.intersect(&non_breaking.minus_from(&Set::range(0, 0x10FFFF)));
            breaking.union(&Set::from_ranges([(0x09, 0x0D), (0x1C, 0x1F)]))
        }
        "javaISOControl" => Set::from_ranges([(0x00, 0x1F), (0x7F, 0x9F)]),
        "javaMirrored" => unicode("Bidi_Mirrored")?,
        "javaIdentifierIgnorable" => ignorable(),
        "javaJavaIdentifierStart" => unicode_all(&["L", "Nl", "Sc", "Pc"]),
        "javaJavaIdentifierPart" => {
            unicode_all(&["L", "Sc", "Pc", "Nd", "Nl", "Mc", "Mn"]).union(&ignorable())
        }
        "javaUnicodeIdentifierStart" => unicode("ID_Start")?,
        "javaUnicodeIdentifierPart" => unicode("ID_Continue")?.union(&ignorable()),
        _ => return None,
    })
}
