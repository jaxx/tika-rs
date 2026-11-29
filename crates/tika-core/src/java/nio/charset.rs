// SPDX-License-Identifier: Apache-2.0

//! The names of `java.nio.charset.Charset`: which charsets the JDK has,
//! their canonical names and their aliases, as JDK 21 reports them
//! (`charsets.txt`, from `Charset.availableCharsets()`; regenerate with
//! `tools/charsets/Dump.java`).
//!
//! Decoding is [`decoder`](super::decoder); no encoders are ported.

use std::collections::HashMap;
use std::fmt;
use std::sync::LazyLock;

/// Charsets Tika defines itself, not the JDK's, so not found by name: the
/// browser-patched ones of `CharsetSupersets` (`PatchedCharset`,
/// [`Charset::patched`]) and the WHATWG `replacement` and `x-user-defined`
/// of tika-encoding-detector-html ([`Charset::custom`]).
const CUSTOM_NAMES: [&str; 4] = [
    "x-Big5-HKSCS-WHATWG",
    "x-eucJP-Open-WHATWG",
    "replacement",
    "x-user-defined",
];

/// The JDK's charsets: one line each, the canonical name and then its
/// aliases, tab-separated.
const TABLE: &str = include_str!("charsets.txt");

struct Registry {
    charsets: Vec<(&'static str, Vec<&'static str>)>,
    /// how many of `charsets` are the JDK's; the rest are the browser
    /// patches of `CharsetSupersets`, which `forName` does not resolve
    jdk_count: usize,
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
    let jdk_count = charsets.len();
    for custom in CUSTOM_NAMES {
        charsets.push((custom, Vec::new()));
    }
    Registry {
        charsets,
        jdk_count,
        by_name,
    }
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
        (0..REGISTRY.jdk_count).map(Charset)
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

impl Charset {
    /// A browser-patched charset of `CharsetSupersets` by name
    /// (`x-Big5-HKSCS-WHATWG`, `x-eucJP-Open-WHATWG`); [`for_name`]
    /// does not resolve these.
    ///
    /// [`for_name`]: Self::for_name
    pub fn patched(name: &str) -> Option<Charset> {
        Self::custom(name).filter(Charset::is_patched)
    }

    /// A charset Tika defines itself by name: the browser-patched ones,
    /// `replacement` and `x-user-defined`. [`for_name`] does not resolve
    /// these.
    ///
    /// [`for_name`]: Self::for_name
    pub fn custom(name: &str) -> Option<Charset> {
        (REGISTRY.jdk_count..REGISTRY.charsets.len())
            .find(|&i| REGISTRY.charsets[i].0 == name)
            .map(Charset)
    }

    /// Whether this is one of the JDK's charsets (not a [`custom`](Self::custom) one).
    pub fn is_jdk(&self) -> bool {
        self.0 < REGISTRY.jdk_count
    }

    /// Whether this is a browser-patched charset (Java: a
    /// `PatchedCharset`, not registered with `Charset.forName`).
    pub fn is_patched(&self) -> bool {
        !self.is_jdk() && self.name().ends_with("-WHATWG")
    }

    /// `PatchedCharset.base()` for a patched charset, else `self`
    /// (`CharsetSupersets.jdkCharset`).
    pub fn jdk_charset(&self) -> Charset {
        match self.name() {
            "x-Big5-HKSCS-WHATWG" => Charset::for_name("Big5-HKSCS").expect("a JDK charset"),
            "x-eucJP-Open-WHATWG" => Charset::for_name("x-eucJP-Open").expect("a JDK charset"),
            _ => *self,
        }
    }
}
