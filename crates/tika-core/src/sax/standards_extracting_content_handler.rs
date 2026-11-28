// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.StandardsText`, `StandardReference` and
//! `StandardsExtractingContentHandler`.
//!
//! Java's patterns are spelled out for fancy-regex: a possessive `X{n,m}+`
//! is the atomic `(?>X{n,m})`; `\d`, `\w`, `\s` and `\p{Blank}` are
//! Java's ASCII classes; `.` excludes Java's line terminators; `(?i:..)`
//! (ASCII-only in Java) is a class per letter; `matches()` is anchored
//! with `\A(?:..)\z`.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::LazyLock;

use fancy_regex::{Regex, RegexBuilder};

use crate::java::java_len;
use crate::metadata::Metadata;
use crate::sax::{ContentHandler, DefaultHandler, SaxResult, standard_organizations_regex};

/// Java `\d`.
const D: &str = "[0-9]";
/// Java `\w`.
const W: &str = "[a-zA-Z0-9_]";
/// Java `\s`.
const S: &str = r"[ \t\n\x0B\x0C\r]";
/// Java `.`: anything but a line terminator.
const DOT: &str = r"[^\n\r\x{85}\x{2028}\x{2029}]";

/// Java's ASCII `(?i:word)`: each letter as a two-case class.
fn ci(word: &str) -> String {
    word.chars()
        .map(|c| {
            if c.is_ascii_alphabetic() {
                format!("[{}{}]", c.to_ascii_uppercase(), c.to_ascii_lowercase())
            } else {
                c.to_string()
            }
        })
        .collect()
}

fn compile(pattern: &str) -> Regex {
    RegexBuilder::new(pattern)
        // Java has no backtracking limit
        .backtrack_limit(usize::MAX)
        .build()
        .unwrap_or_else(|e| panic!("bad pattern {pattern}: {e}"))
}

/// `matches()`: the whole string.
fn anchored(pattern: &str) -> Regex {
    compile(&format!(r"\A(?:{pattern})\z"))
}

fn is_match(re: &Regex, text: &str) -> bool {
    re.is_match(text).expect("no backtracking limit")
}

/// `REGEX_HEADER`: a numbered, upper-case header line.
static HEADER: LazyLock<Regex> = LazyLock::new(|| {
    compile(&format!(
        r"((?>{D}{{1,10}})\.(?>(?:(?>{D}{{1,10}})\.?){{0,10}}))[ \t]+(?>(?:(?>[A-Z]{{1,64}})(?>(?:{S}(?>[A-Z]{{1,64}})){{0,256}})){{5,10}})"
    ))
});

/// `REGEX_APPLICABLE_DOCUMENTS`, as `matches()`.
static APPLICABLE_DOCUMENTS: LazyLock<Regex> = LazyLock::new(|| {
    anchored(&format!(
        "{DOT}*{}{S}{}|{}|{}|{}|{}|{}{DOT}*",
        ci("APPLICABLE"),
        ci("DOCUMENTS"),
        ci("REFERENCE"),
        ci("STANDARD"),
        ci("REQUIREMENT"),
        ci("GUIDELINE"),
        ci("COMPLIANCE"),
    ))
});

/// `REGEX_STANDARD_TYPE`.
fn standard_type() -> String {
    format!("({S}(?:{}|{}))", ci("Publication"), ci("Standard"))
}

/// `REGEX_IDENTIFIER`.
const IDENTIFIER: &str = r"(?P<identifier>(?:(?>[0-9]{3,64})|(?:(?>[A-Z]{1,64})[-_.]?(?>[0-9]{2,64})))(?>(?:[-_.]?(?>[A-Z0-9]{1,64})){0,64}))";

/// `REGEX_FALLBACK`: something that looks like a standard reference.
static FALLBACK: LazyLock<Regex> = LazyLock::new(|| {
    compile(&format!(
        r"\(?(?P<mainOrganization>[A-Z](?>{W}{{1,64}}))\)?(?:(?:{S}?(?P<separator>/){S}?)(?:(?>{W}{{1,64}}){S})*\(?(?P<secondOrganization>[A-Z](?>{W}{{1,64}}))\)?)?{}?(?:-|{S})?{}",
        standard_type(),
        IDENTIFIER
    ))
});

/// `REGEX_STANDARD`, as `matches()`: a known organization in the text.
static STANDARD: LazyLock<Regex> = LazyLock::new(|| {
    let org = standard_organizations_regex();
    anchored(&format!("{DOT}*{org}{DOT}+{org}?{DOT}*"))
});

/// `".*" + REGEX_STANDARD_TYPE + ".*"`, as `matches()`.
static HAS_STANDARD_TYPE: LazyLock<Regex> =
    LazyLock::new(|| anchored(&format!("{DOT}*{}{DOT}*", standard_type())));

/// `StandardReference`: a reference to a standard, with how sure the
/// finder is (0 to 1, in steps of 0.25).
#[derive(Debug, Clone, PartialEq)]
pub struct StandardReference {
    main_organization: String,
    separator: Option<String>,
    second_organization: Option<String>,
    identifier: String,
    score: f64,
}

impl StandardReference {
    /// `new StandardReferenceBuilder(mainOrganization, identifier)`.
    pub fn builder(
        main_organization: impl Into<String>,
        identifier: impl Into<String>,
    ) -> StandardReferenceBuilder {
        StandardReferenceBuilder {
            main_organization: main_organization.into(),
            identifier: identifier.into(),
            separator: None,
            second_organization: None,
            score: 0.0,
        }
    }

    pub fn get_main_organization_acronym(&self) -> &str {
        &self.main_organization
    }

    pub fn set_main_organization_acronym(&mut self, acronym: impl Into<String>) {
        self.main_organization = acronym.into();
    }

    pub fn get_separator(&self) -> Option<&str> {
        self.separator.as_deref()
    }

    pub fn set_separator(&mut self, separator: Option<String>) {
        self.separator = separator;
    }

    pub fn get_second_organization_acronym(&self) -> Option<&str> {
        self.second_organization.as_deref()
    }

    pub fn set_second_organization_acronym(&mut self, acronym: Option<String>) {
        self.second_organization = acronym;
    }

    pub fn get_identifier(&self) -> &str {
        &self.identifier
    }

    pub fn set_identifier(&mut self, identifier: impl Into<String>) {
        self.identifier = identifier.into();
    }

    pub fn get_score(&self) -> f64 {
        self.score
    }

    pub fn set_score(&mut self, score: f64) {
        self.score = score;
    }
}

/// `toString()`: `main[separator second] identifier`.
impl fmt::Display for StandardReference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.main_organization)?;
        if let Some(separator) = self.separator.as_deref().filter(|s| !s.is_empty()) {
            // Java appends a null second organization as "null"
            let second = self.second_organization.as_deref().unwrap_or("null");
            write!(f, "{separator}{second}")?;
        }
        write!(f, " {}", self.identifier)
    }
}

/// `StandardReference.StandardReferenceBuilder`.
#[derive(Debug, Clone)]
pub struct StandardReferenceBuilder {
    main_organization: String,
    identifier: String,
    separator: Option<String>,
    second_organization: Option<String>,
    score: f64,
}

impl StandardReferenceBuilder {
    pub fn set_second_organization(
        mut self,
        separator: Option<String>,
        second_organization: Option<String>,
    ) -> Self {
        self.separator = separator;
        self.second_organization = second_organization;
        self
    }

    pub fn set_score(mut self, score: f64) -> Self {
        self.score = score;
        self
    }

    pub fn build(self) -> StandardReference {
        StandardReference {
            main_organization: self.main_organization,
            separator: self.separator,
            second_organization: self.second_organization,
            identifier: self.identifier,
            score: self.score,
        }
    }
}

/// `StandardsText.extractStandardReferences(text, threshold)`: the
/// references scoring at least `threshold`, in text order.
pub fn extract_standard_references(text: &str, threshold: f64) -> Vec<StandardReference> {
    let headers = find_headers(text);
    find_standards(text, &headers, threshold)
}

/// `findHeaders`: each header's text by its start (a byte offset here;
/// only its order against match starts is used).
fn find_headers(text: &str) -> BTreeMap<usize, String> {
    HEADER
        .find_iter(text)
        .map(|m| m.expect("no backtracking limit"))
        .map(|m| (m.start(), m.as_str().to_string()))
        .collect()
}

fn find_standards(
    text: &str,
    headers: &BTreeMap<usize, String>,
    threshold: f64,
) -> Vec<StandardReference> {
    let mut standards = Vec::new();
    for caps in FALLBACK.captures_iter(text) {
        let caps = caps.expect("no backtracking limit");
        let group = caps.get(0).expect("group 0");
        let name = |n: &str| caps.name(n).map(|m| m.as_str().to_string());
        let builder = StandardReference::builder(
            name("mainOrganization").expect("always matches"),
            name("identifier").expect("always matches"),
        )
        .set_second_organization(name("separator"), name("secondOrganization"));

        let mut score = 0.25;
        // a known standard organization
        if is_match(&STANDARD, group.as_str()) {
            score += 0.25;
        }
        // the word "Publication" or "Standard"
        if is_match(&HAS_STANDARD_TYPE, group.as_str()) {
            score += 0.25;
        }
        // Java's header walk, kept as is: the header before the first one
        // past the match, or (no header past it) the next-to-last header;
        // a start of 0 only counts when a header starts there.
        let mut start_header = 0;
        let mut end_header = 0;
        for &key in headers.keys() {
            start_header = end_header;
            end_header = key;
            if end_header > group.start() {
                break;
            }
        }
        // found within "Applicable Documents" and equivalent sections
        if headers
            .get(&start_header)
            .is_some_and(|h| is_match(&APPLICABLE_DOCUMENTS, h))
        {
            score += 0.25;
        }
        let reference = builder.set_score(score).build();
        if score >= threshold {
            standards.push(reference);
        }
    }
    standards
}

/// The longest prefix of `s` with at most `units` UTF-16 units (a cut
/// inside a surrogate pair rounds down; Java would keep half the pair).
fn utf16_prefix(s: &str, units: usize) -> &str {
    let mut count = 0;
    for (i, c) in s.char_indices() {
        count += c.len_utf16();
        if count > units {
            return &s[..i];
        }
    }
    s
}

/// `StandardsExtractingContentHandler`: passes every event on and keeps up
/// to `max_buffer_length` UTF-16 units of text (100 000 by default, `-1`
/// for no limit); at the end of the document, the standard references
/// in it that score at least the threshold (default 0) are queued for
/// the `standard_references` metadata key. Java adds them to the metadata
/// object it holds; here the caller applies them with
/// [`sync_metadata`](Self::sync_metadata).
pub struct StandardsExtractingContentHandler<'a> {
    handler: Box<dyn ContentHandler + 'a>,
    text: String,
    /// `java_len(text)`
    text_units: usize,
    max_buffer_length: i32,
    threshold: f64,
    pending: Vec<String>,
}

impl fmt::Debug for StandardsExtractingContentHandler<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StandardsExtractingContentHandler")
            .field("max_buffer_length", &self.max_buffer_length)
            .field("threshold", &self.threshold)
            .field("pending", &self.pending)
            .finish_non_exhaustive()
    }
}

impl Default for StandardsExtractingContentHandler<'_> {
    /// The protected no-argument constructor: decorates a `DefaultHandler`.
    fn default() -> Self {
        Self::new(DefaultHandler)
    }
}

impl<'a> StandardsExtractingContentHandler<'a> {
    /// The metadata key the references go under.
    pub const STANDARD_REFERENCES: &'static str = "standard_references";

    pub fn new(handler: impl ContentHandler + 'a) -> Self {
        StandardsExtractingContentHandler {
            handler: Box::new(handler),
            text: String::new(),
            text_units: 0,
            max_buffer_length: 100_000,
            threshold: 0.0,
            pending: Vec::new(),
        }
    }

    pub fn get_threshold(&self) -> f64 {
        self.threshold
    }

    pub fn set_threshold(&mut self, score: f64) {
        self.threshold = score;
    }

    pub fn set_max_buffer_length(&mut self, max_buffer_length: i32) {
        self.max_buffer_length = max_buffer_length;
    }

    /// Adds the references found (Java adds them at `endDocument`) to
    /// `metadata` under `standard_references`, once.
    pub fn sync_metadata(&mut self, metadata: &mut Metadata) {
        for reference in self.pending.drain(..) {
            metadata.add_str(Self::STANDARD_REFERENCES, reference.as_str());
        }
    }
}

impl ContentHandler for StandardsExtractingContentHandler<'_> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut *self.handler)
    }

    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(&*self.handler)
    }

    /// Past the buffer limit the text is cut, for the buffer and (as in
    /// Java) for the decorated handler too.
    fn characters(&mut self, ch: &str) -> SaxResult {
        let ch = match usize::try_from(self.max_buffer_length) {
            Ok(max) => utf16_prefix(ch, max.saturating_sub(self.text_units)),
            Err(_) => ch,
        };
        self.text.push_str(ch);
        self.text_units += java_len(ch);
        match self.handler.characters(ch) {
            Ok(()) => Ok(()),
            Err(e) => self.handle_exception(e),
        }
    }

    fn end_document(&mut self) -> SaxResult {
        if let Err(e) = self.handler.end_document() {
            return self.handle_exception(e);
        }
        for reference in extract_standard_references(&self.text, self.threshold) {
            self.pending.push(reference.to_string());
        }
        Ok(())
    }
}
