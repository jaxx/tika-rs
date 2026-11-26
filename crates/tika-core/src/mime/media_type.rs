// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.mime.MediaType`.

use std::collections::BTreeMap;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::LazyLock;

use regex::Regex;

use crate::util::java_trim;

/// Java regex `\s` (ASCII only).
const WS: &str = r"[\x20\t\n\x0B\x0C\r]";

/// Java `VALID_CHARS` = `[^\c\(\)<>@,;:\\"/\[\]\?=\s]+`.
/// Java's `\c\` consumes the backslash and means U+001C, so the effective
/// excluded set is U+001C, the tspecials and ASCII whitespace.
const VALID: &str = r#"([^\x1C()<>@,;:\\"/\[\]?=\x20\t\n\x0B\x0C\r]+)"#;

/// Chars Java quotes-and-escapes in parameter values (`SPECIAL`).
const SPECIAL: &str = "()<>@,;:\\\"/[]?=";

static TYPE_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?s)\A{WS}*{VALID}{WS}*/{WS}*{VALID}{WS}*($|;.*)\z"
    ))
    .expect("TYPE_PATTERN")
});

/// Java: `(?is)\s*(charset\s*=\s*[^\c;\s]+)\s*;\s*VALID\s*/\s*VALID\s*`.
/// Quirk kept: `[^\c;\s]` means "not U+007B (`{`, = `;` ^ 0x40) and not
/// whitespace" — `;` itself is *not* excluded. `(?i)` only ever affected the
/// literal `charset`, spelled out here as ASCII classes.
static CHARSET_FIRST_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?s)\A{WS}*([cC][hH][aA][rR][sS][eE][tT]{WS}*={WS}*[^{{\x20\t\n\x0B\x0C\r]+){WS}*;{WS}*{VALID}{WS}*/{WS}*{VALID}{WS}*\z"
    ))
    .expect("CHARSET_FIRST_PATTERN")
});

/// An Internet media type (`type/subtype; key=value`). Immutable.
///
/// Equality, ordering and hashing use the canonical string form, as in Java.
#[derive(Clone)]
pub struct MediaType {
    string: String,
    slash: usize,
    semicolon: usize,
    parameters: BTreeMap<String, String>,
}

pub static OCTET_STREAM: LazyLock<MediaType> =
    LazyLock::new(|| MediaType::simple("application/octet-stream"));
pub static EMPTY: LazyLock<MediaType> = LazyLock::new(|| MediaType::simple("application/x-empty"));
pub static TEXT_PLAIN: LazyLock<MediaType> = LazyLock::new(|| MediaType::simple("text/plain"));
pub static TEXT_HTML: LazyLock<MediaType> = LazyLock::new(|| MediaType::simple("text/html"));
pub static APPLICATION_XML: LazyLock<MediaType> =
    LazyLock::new(|| MediaType::simple("application/xml"));
pub static APPLICATION_ZIP: LazyLock<MediaType> =
    LazyLock::new(|| MediaType::simple("application/zip"));

impl MediaType {
    /// Java `new MediaType(type, subtype)`.
    pub fn new(type_: &str, subtype: &str) -> Self {
        Self::with_params(type_, subtype, std::iter::empty::<(&str, &str)>())
    }

    /// Java `new MediaType(type, subtype, parameters)`: trims and lowercases
    /// type, subtype and parameter keys; parameters are sorted by key.
    pub fn with_params<I, K, V>(type_: &str, subtype: &str, parameters: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<str>,
        V: Into<String>,
    {
        let type_ = java_trim(type_).to_lowercase();
        let subtype = java_trim(subtype).to_lowercase();
        let slash = type_.len();
        let semicolon = slash + 1 + subtype.len();

        let map: BTreeMap<String, String> = parameters
            .into_iter()
            .map(|(k, v)| (java_trim(k.as_ref()).to_lowercase(), v.into()))
            .collect();

        let mut string = format!("{type_}/{subtype}");
        for (key, value) in &map {
            string.push_str("; ");
            string.push_str(key);
            string.push('=');
            let needs_quotes = value.chars().any(|c| {
                SPECIAL.contains(c) || matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r')
            });
            if needs_quotes {
                string.push('"');
                for c in value.chars() {
                    if SPECIAL.contains(c) {
                        string.push('\\');
                    }
                    string.push(c);
                }
                string.push('"');
            } else {
                string.push_str(value);
            }
        }

        MediaType {
            string,
            slash,
            semicolon,
            parameters: map,
        }
    }

    /// A type known to be already canonical and parameter-free.
    fn simple(s: &str) -> Self {
        let slash = s.find('/').expect("simple media type has a slash");
        MediaType {
            string: s.to_string(),
            slash,
            semicolon: s.len(),
            parameters: BTreeMap::new(),
        }
    }

    /// Java `new MediaType(type, Map)`: this type with `parameters` merged
    /// over its existing ones.
    pub fn with_parameters<I, K, V>(&self, parameters: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<str>,
        V: Into<String>,
    {
        let mut union: Vec<(String, String)> = self
            .parameters
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        union.extend(
            parameters
                .into_iter()
                .map(|(k, v)| (k.as_ref().to_string(), v.into())),
        );
        Self::with_params(self.type_(), self.subtype(), union)
    }

    /// Java `new MediaType(type, name, value)` / `new MediaType(type, Charset)`.
    pub fn with_param(&self, name: &str, value: &str) -> Self {
        self.with_parameters([(name, value)])
    }

    pub fn application(subtype: &str) -> Option<Self> {
        Self::parse(&format!("application/{subtype}"))
    }
    pub fn audio(subtype: &str) -> Option<Self> {
        Self::parse(&format!("audio/{subtype}"))
    }
    pub fn image(subtype: &str) -> Option<Self> {
        Self::parse(&format!("image/{subtype}"))
    }
    pub fn text(subtype: &str) -> Option<Self> {
        Self::parse(&format!("text/{subtype}"))
    }
    pub fn video(subtype: &str) -> Option<Self> {
        Self::parse(&format!("video/{subtype}"))
    }

    /// Java `MediaType.parse`. Returns `None` where Java returns `null`.
    pub fn parse(s: &str) -> Option<Self> {
        let slash = s.find('/')?;
        if is_simple_name(&s[..slash]) && is_simple_name(&s[slash + 1..]) {
            return Some(Self::simple(s));
        }
        if let Some(c) = TYPE_PATTERN.captures(s) {
            return Some(Self::with_params(
                &c[1],
                &c[2],
                parse_parameters(c.get(3).map_or("", |m| m.as_str())),
            ));
        }
        if let Some(c) = CHARSET_FIRST_PATTERN.captures(s) {
            return Some(Self::with_params(&c[2], &c[3], parse_parameters(&c[1])));
        }
        None
    }

    /// This type without parameters.
    pub fn base_type(&self) -> Self {
        if self.parameters.is_empty() {
            self.clone()
        } else {
            Self::simple(&self.string[..self.semicolon])
        }
    }

    /// Top-level type (`text` in `text/plain`). Java `getType()`.
    pub fn type_(&self) -> &str {
        &self.string[..self.slash]
    }

    pub fn subtype(&self) -> &str {
        &self.string[self.slash + 1..self.semicolon]
    }

    pub fn has_parameters(&self) -> bool {
        !self.parameters.is_empty()
    }

    /// Parameters, sorted by (lowercased) key.
    pub fn parameters(&self) -> &BTreeMap<String, String> {
        &self.parameters
    }

    pub fn as_str(&self) -> &str {
        &self.string
    }
}

/// Java `isSimpleName`: non-empty, only `[a-z0-9+._-]`.
fn is_simple_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|c| matches!(c, b'-' | b'+' | b'.' | b'_' | b'0'..=b'9' | b'a'..=b'z'))
}

/// Java `parseParameters`; later duplicates win, as with `HashMap.put`.
fn parse_parameters(mut s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    while !s.is_empty() {
        let mut key = s;
        let mut value = "";
        if let Some(semi) = s.find(';') {
            key = &s[..semi];
            s = &s[semi + 1..];
        } else {
            s = "";
        }
        if let Some(eq) = key.find('=') {
            value = &key[eq + 1..];
            key = &key[..eq];
        }
        let key = java_trim(key);
        if !key.is_empty() {
            out.push((key.to_string(), unquote(java_trim(value)).to_string()));
        }
    }
    out
}

fn unquote(s: &str) -> &str {
    s.trim_start_matches(['"', '\''])
        .trim_end_matches(['"', '\''])
}

impl fmt::Display for MediaType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.string)
    }
}

impl fmt::Debug for MediaType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "MediaType({:?})", self.string)
    }
}

impl PartialEq for MediaType {
    fn eq(&self, other: &Self) -> bool {
        self.string == other.string
    }
}
impl Eq for MediaType {}

impl Hash for MediaType {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.string.hash(state);
    }
}

impl PartialOrd for MediaType {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for MediaType {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.string.cmp(&other.string)
    }
}
