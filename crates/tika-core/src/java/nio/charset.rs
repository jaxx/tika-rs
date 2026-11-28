// SPDX-License-Identifier: Apache-2.0

//! The names of `java.nio.charset.Charset`: which charsets the JDK has,
//! their canonical names and their aliases, as JDK 21 reports them
//! (`charsets.txt`, from `Charset.availableCharsets()`; regenerate with
//! `tools/charsets/Dump.java`).
//!
//! Only the names: encoding and decoding go through `encoding_rs`, which
//! does not cover every JDK charset (the EBCDIC `IBM*` ones, for one).

use std::collections::HashMap;
use std::fmt;
use std::sync::LazyLock;

/// The JDK's charsets: one line each, the canonical name and then its
/// aliases, tab-separated.
const TABLE: &str = include_str!("charsets.txt");

struct Registry {
    charsets: Vec<(&'static str, Vec<&'static str>)>,
    /// lower-cased canonical names and aliases → index
    by_name: HashMap<String, usize>,
}

static REGISTRY: LazyLock<Registry> = LazyLock::new(|| {
    let mut charsets = Vec::new();
    let mut by_name = HashMap::new();
    for line in TABLE
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let mut names = line.split('\t');
        let canonical = names.next().expect("a name");
        let aliases: Vec<&'static str> = names.collect();
        let index = charsets.len();
        by_name.insert(canonical.to_ascii_lowercase(), index);
        for alias in &aliases {
            by_name.entry(alias.to_ascii_lowercase()).or_insert(index);
        }
        charsets.push((canonical, aliases));
    }
    Registry { charsets, by_name }
});

/// A JDK charset, by name.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Charset(usize);

/// Why [`Charset::for_name`] found no charset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CharsetError {
    /// `IllegalCharsetNameException`: the name is not a legal charset
    /// name.
    IllegalCharsetName(String),
    /// `UnsupportedCharsetException`: a legal name the JDK does not have.
    UnsupportedCharset(String),
}

impl fmt::Display for CharsetError {
    /// Java's message: the name.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CharsetError::IllegalCharsetName(n) | CharsetError::UnsupportedCharset(n) => {
                f.write_str(n)
            }
        }
    }
}

impl std::error::Error for CharsetError {}

/// Java's `Charset.checkName`: letters, digits and, past the first
/// character, `-+:_.`; not empty.
fn check_name(name: &str) -> Result<(), CharsetError> {
    let legal = !name.is_empty()
        && name.chars().enumerate().all(|(i, c)| {
            c.is_ascii_alphanumeric() || (i != 0 && matches!(c, '-' | '+' | ':' | '_' | '.'))
        });
    if legal {
        Ok(())
    } else {
        Err(CharsetError::IllegalCharsetName(name.to_string()))
    }
}

impl Charset {
    /// `Charset.forName(name)`: by canonical name or alias, ignoring ASCII
    /// case.
    pub fn for_name(name: &str) -> Result<Charset, CharsetError> {
        // Java looks the name up first and checks it only when not found
        if let Some(&index) = REGISTRY.by_name.get(&name.to_ascii_lowercase()) {
            return Ok(Charset(index));
        }
        check_name(name)?;
        Err(CharsetError::UnsupportedCharset(name.to_string()))
    }

    /// `Charset.isSupported(name)`; an illegal name is an error, as Java.
    pub fn is_supported(name: &str) -> Result<bool, CharsetError> {
        match Self::for_name(name) {
            Ok(_) => Ok(true),
            Err(CharsetError::UnsupportedCharset(_)) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// `name()`: the canonical name.
    pub fn name(&self) -> &'static str {
        REGISTRY.charsets[self.0].0
    }

    /// `aliases()`, sorted.
    pub fn aliases(&self) -> &'static [&'static str] {
        &REGISTRY.charsets[self.0].1
    }

    /// `availableCharsets().values()`, by canonical name.
    pub fn available_charsets() -> impl Iterator<Item = Charset> {
        (0..REGISTRY.charsets.len()).map(Charset)
    }
}

impl fmt::Debug for Charset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Charset({})", self.name())
    }
}

impl fmt::Display for Charset {
    /// `toString()`: the canonical name.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
