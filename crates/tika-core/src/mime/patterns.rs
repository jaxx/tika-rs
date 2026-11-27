// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.mime.Patterns`.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};

use crate::error::{Result, TikaError};
use crate::java::regex::{Latin1Regex, Latin1Text};
use crate::java::{java_compare, java_len};
use crate::mime::{MediaType, MediaTypeRegistry, MimeType};

/// File name patterns of the known types: exact names, `*extension`
/// patterns, and other globs (tried longest first).
///
/// Java keeps the `MediaTypeRegistry` it was built with (the one the
/// reader is filling in); here each `add` is given the registry as it
/// stands at that moment, which is the same view. Values are the types'
/// media types (Java: the `MimeType`s, compared by identity, which within
/// one `MimeTypes` is media type equality).
#[derive(Debug, Default)]
pub struct Patterns {
    names: HashMap<String, MediaType>,
    extensions: HashMap<String, MediaType>,
    globs: BTreeMap<GlobKey, (MediaType, GlobMatcher)>,
    /// In UTF-16 units, as Java's `String.length()`.
    min_extension_length: usize,
    max_extension_length: usize,
}

/// Java's `LengthComparator`: longer first, then `String.compareTo`.
#[derive(Debug, PartialEq, Eq)]
struct GlobKey(String);

impl Ord for GlobKey {
    fn cmp(&self, other: &Self) -> Ordering {
        java_len(&other.0)
            .cmp(&java_len(&self.0))
            .then_with(|| java_compare(&self.0, &other.0))
    }
}

impl PartialOrd for GlobKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, Copy)]
enum GlobToken {
    /// `?` → Java `.`: one code point that is not a line terminator.
    One,
    /// `*` → Java `.*`.
    Any,
    Literal(char),
}

#[derive(Debug)]
enum GlobMatcher {
    /// A glob compiled by `compile`: only literals, `.` and `.*`, matched
    /// here directly with Java's semantics.
    Wildcard(Vec<GlobToken>),
    /// A pattern given as a Java regex.
    Regex(Latin1Regex),
}

/// Java `.` (no `DOTALL`, no `UNIX_LINES`) excludes these.
fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

fn wildcard_matches(tokens: &[GlobToken], name: &[char]) -> bool {
    // reach[j]: tokens so far can consume exactly name[..j].
    let mut reach = vec![false; name.len() + 1];
    reach[0] = true;
    for token in tokens {
        let mut next = vec![false; name.len() + 1];
        match *token {
            GlobToken::Any => {
                for j in 0..=name.len() {
                    next[j] =
                        reach[j] || (j > 0 && next[j - 1] && !is_line_terminator(name[j - 1]));
                }
            }
            GlobToken::One => {
                for j in 1..=name.len() {
                    next[j] = reach[j - 1] && !is_line_terminator(name[j - 1]);
                }
            }
            GlobToken::Literal(c) => {
                for j in 1..=name.len() {
                    next[j] = reach[j - 1] && name[j - 1] == c;
                }
            }
        }
        reach = next;
    }
    reach[name.len()]
}

impl GlobMatcher {
    /// `Pattern.matcher(name).matches()`.
    fn matches(&self, name: &str) -> bool {
        match self {
            GlobMatcher::Wildcard(tokens) => {
                wildcard_matches(tokens, &name.chars().collect::<Vec<_>>())
            }
            GlobMatcher::Regex(regex) => {
                // Deviation: the Java-regex engine runs over Latin-1 text,
                // so a name with a character above U+00FF never matches a
                // regex glob.
                let bytes: Option<Vec<u8>> = name.chars().map(|c| u8::try_from(c).ok()).collect();
                match bytes {
                    Some(bytes) => {
                        let text = Latin1Text::new(&bytes);
                        regex.looking_at(&text, 0, text.len())
                    }
                    None => false,
                }
            }
        }
    }
}

/// `compile(glob)`: the regex string Java builds; it is the glob's key.
fn compile(glob: &str) -> String {
    let mut pattern = String::from("\\A");
    for ch in glob.chars() {
        match ch {
            '?' => pattern.push('.'),
            '*' => pattern.push_str(".*"),
            _ => {
                if "\\[]^.-$+(){}|".contains(ch) {
                    pattern.push('\\');
                }
                pattern.push(ch);
            }
        }
    }
    pattern.push_str("\\z");
    pattern
}

fn wildcard_tokens(glob: &str) -> Vec<GlobToken> {
    glob.chars()
        .map(|ch| match ch {
            '?' => GlobToken::One,
            '*' => GlobToken::Any,
            c => GlobToken::Literal(c),
        })
        .collect()
}

/// The Java-regex glob compiled for a whole-string match. A malformed
/// pattern panics like Java's unchecked `PatternSyntaxException`.
fn regex_matcher(pattern: &str) -> GlobMatcher {
    // `matches()` == `lookingAt()` of `(?:p)\z`.
    let wrapped = format!("(?:{pattern})\\z");
    match Latin1Regex::compile(&wrapped, 0) {
        Ok(regex) => GlobMatcher::Regex(regex),
        Err(_) => {
            // Report the error against the pattern as written.
            let e = Latin1Regex::compile(pattern, 0).err();
            match e {
                Some(e) => panic!("{e}"),
                None => panic!("invalid glob regex: {pattern}"),
            }
        }
    }
}

impl Patterns {
    pub fn new() -> Self {
        Patterns {
            min_extension_length: usize::MAX,
            ..Default::default()
        }
    }

    /// `add(pattern, type)`: a glob pattern.
    pub fn add(
        &mut self,
        pattern: &str,
        type_: &mut MimeType,
        registry: &MediaTypeRegistry,
    ) -> Result<()> {
        self.add_with(pattern, false, type_, registry)
    }

    /// `add(pattern, isJavaRegex, type)`. A plain name is an exact-name
    /// pattern; `*ext` (no other wildcard) is an extension, also recorded
    /// on `type_`; anything else is a glob. Conflicting patterns fail with
    /// a `MimeTypeException`.
    pub fn add_with(
        &mut self,
        pattern: &str,
        is_java_regex: bool,
        type_: &mut MimeType,
        registry: &MediaTypeRegistry,
    ) -> Result<()> {
        let t = type_.get_type().clone();
        if is_java_regex {
            self.add_glob(pattern.to_string(), || regex_matcher(pattern), t, registry)
        } else if !pattern.contains(['*', '?', '[']) {
            self.add_name(pattern, t, registry)
        } else if pattern.starts_with('*') && !pattern[1..].contains(['*', '?', '[']) {
            let extension = &pattern[1..];
            self.add_extension(extension, t, registry)?;
            type_.add_extension(extension);
            Ok(())
        } else {
            let matcher = || GlobMatcher::Wildcard(wildcard_tokens(pattern));
            self.add_glob(compile(pattern), matcher, t, registry)
        }
    }

    /// The shared rule of `addName`/`addExtension`/`addGlob`: replace a
    /// supertype, keep a specialization or the same type, else conflict.
    fn should_replace(
        previous: Option<&MediaType>,
        t: &MediaType,
        registry: &MediaTypeRegistry,
        what: &str,
        key: &str,
    ) -> Result<bool> {
        match previous {
            None => Ok(true),
            Some(p) if registry.is_specialization_of(p, t) => Ok(true),
            Some(p) if p == t || registry.is_specialization_of(t, p) => Ok(false),
            Some(_) => Err(TikaError::mime_type(format!(
                "Conflicting {what} pattern: {key}"
            ))),
        }
    }

    fn add_name(&mut self, name: &str, t: MediaType, registry: &MediaTypeRegistry) -> Result<()> {
        if Self::should_replace(self.names.get(name), &t, registry, "name", name)? {
            self.names.insert(name.to_string(), t);
        }
        Ok(())
    }

    fn add_extension(
        &mut self,
        extension: &str,
        t: MediaType,
        registry: &MediaTypeRegistry,
    ) -> Result<()> {
        let previous = self.extensions.get(extension);
        if Self::should_replace(previous, &t, registry, "extension", extension)? {
            self.extensions.insert(extension.to_string(), t);
            let length = java_len(extension);
            self.min_extension_length = self.min_extension_length.min(length);
            self.max_extension_length = self.max_extension_length.max(length);
        }
        Ok(())
    }

    fn add_glob(
        &mut self,
        glob: String,
        matcher: impl FnOnce() -> GlobMatcher,
        t: MediaType,
        registry: &MediaTypeRegistry,
    ) -> Result<()> {
        let key = GlobKey(glob);
        let previous = self.globs.get(&key).map(|(p, _)| p);
        if Self::should_replace(previous, &t, registry, "glob", &key.0)? {
            self.globs.insert(key, (t, matcher()));
        }
        Ok(())
    }

    /// `matches(name)`: the type for a resource name, or `None`. Exact
    /// names first, then the longest matching extension, then globs
    /// longest first. Case-sensitive.
    pub fn matches(&self, name: &str) -> Option<&MediaType> {
        if let Some(t) = self.names.get(name) {
            return Some(t);
        }

        // Suffixes by UTF-16 length. A length that would split a surrogate
        // pair gives Java a string with a lone surrogate, which no
        // extension equals, so it is skipped.
        let name_len = java_len(name);
        let max_length = self.max_extension_length.min(name_len);
        if max_length >= self.min_extension_length {
            let mut suffix_at = HashMap::new();
            let mut units = 0;
            suffix_at.insert(0, name.len());
            for (i, c) in name.char_indices().rev() {
                units += c.len_utf16();
                if units > max_length {
                    break;
                }
                suffix_at.insert(units, i);
            }
            for n in (self.min_extension_length..=max_length).rev() {
                if let Some(&i) = suffix_at.get(&n)
                    && let Some(t) = self.extensions.get(&name[i..])
                {
                    return Some(t);
                }
            }
        }

        self.globs
            .values()
            .find(|(_, m)| m.matches(name))
            .map(|(t, _)| t)
    }
}
