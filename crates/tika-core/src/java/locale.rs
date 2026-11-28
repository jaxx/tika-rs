// SPDX-License-Identifier: Apache-2.0

//! `java.util.Locale`, as far as BCP 47 language tags go:
//! `forLanguageTag`, `Locale.Builder` (language, script, region),
//! `toLanguageTag` and `equals`, matching JDK 21 (checked against its
//! output, `tests/fixtures/locale/jdk21.tsv`).
//!
//! Parsing stops at the first ill-formed subtag and keeps what came
//! before; an extlang replaces the language (`zh-yue` is `yue`); the
//! legacy tags of RFC 5646 are mapped whole; the old ISO 639 codes `iw`,
//! `in` and `ji` become `he`, `id` and `yi`; variants keep their case.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// `LanguageTag.LEGACY`: the grandfathered tags and what they mean.
const LEGACY: &[(&str, &str)] = &[
    ("art-lojban", "jbo"),
    ("cel-gaulish", "xtg-x-cel-gaulish"),
    ("en-gb-oed", "en-GB-x-oed"),
    ("i-ami", "ami"),
    ("i-bnn", "bnn"),
    ("i-default", "en-x-i-default"),
    ("i-enochian", "und-x-i-enochian"),
    ("i-hak", "hak"),
    ("i-klingon", "tlh"),
    ("i-lux", "lb"),
    ("i-mingo", "see-x-i-mingo"),
    ("i-navajo", "nv"),
    ("i-pwn", "pwn"),
    ("i-tao", "tao"),
    ("i-tay", "tay"),
    ("i-tsu", "tsu"),
    ("no-bok", "nb"),
    ("no-nyn", "nn"),
    ("sgn-be-fr", "sfb"),
    ("sgn-be-nl", "vgt"),
    ("sgn-ch-de", "sgg"),
    ("zh-guoyu", "cmn"),
    ("zh-hakka", "hak"),
    ("zh-min", "nan-x-zh-min"),
    ("zh-min-nan", "nan"),
    ("zh-xiang", "hsn"),
];

fn alpha(s: &str, min: usize, max: usize) -> bool {
    (min..=max).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphabetic())
}

fn alphanum(s: &str, min: usize, max: usize) -> bool {
    (min..=max).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn is_language(s: &str) -> bool {
    alpha(s, 2, 8)
}

fn is_extlang(s: &str) -> bool {
    alpha(s, 3, 3)
}

fn is_script(s: &str) -> bool {
    alpha(s, 4, 4)
}

fn is_region(s: &str) -> bool {
    alpha(s, 2, 2) || (s.len() == 3 && s.bytes().all(|b| b.is_ascii_digit()))
}

fn is_variant(s: &str) -> bool {
    alphanum(s, 5, 8) || (s.len() == 4 && s.as_bytes()[0].is_ascii_digit() && alphanum(s, 4, 4))
}

fn is_extension_singleton(s: &str) -> bool {
    s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() && !s.eq_ignore_ascii_case("x")
}

fn is_private_use_prefix(s: &str) -> bool {
    s.eq_ignore_ascii_case("x")
}

/// The old ISO 639 codes, as JDK 17+ maps them.
fn modern_language(language: String) -> String {
    match language.as_str() {
        "iw" => "he".to_string(),
        "in" => "id".to_string(),
        "ji" => "yi".to_string(),
        _ => language,
    }
}

fn title_case(s: &str) -> String {
    let lower = s.to_ascii_lowercase();
    let mut chars = lower.chars();
    match chars.next() {
        Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
        None => String::new(),
    }
}

/// The Unicode locale extension (`u`) in canonical form: attributes,
/// then keywords by key, lower-cased.
fn canonical_unicode_extension(value: &str) -> String {
    let mut attributes = BTreeSet::new();
    let mut keywords: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut key: Option<String> = None;
    for subtag in value.split('-') {
        let is_key = subtag.len() == 2;
        if is_key {
            key = Some(subtag.to_string());
            keywords.entry(subtag.to_string()).or_default();
        } else if let Some(k) = &key {
            keywords.get_mut(k).expect("entry").push(subtag.to_string());
        } else {
            attributes.insert(subtag.to_string());
        }
    }
    let mut out: Vec<String> = attributes.into_iter().collect();
    for (k, types) in keywords {
        out.push(k);
        out.extend(types);
    }
    out.join("-")
}

/// `java.util.Locale`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Locale {
    language: String,
    script: String,
    region: String,
    /// `_`-joined, case kept
    variant: String,
    /// singleton → its subtags, `-`-joined, lower-cased
    extensions: BTreeMap<char, String>,
    /// the private use (`x`) subtags, `-`-joined, lower-cased
    private_use: Option<String>,
}

impl Locale {
    /// `Locale.forLanguageTag(languageTag)`.
    pub fn for_language_tag(language_tag: &str) -> Locale {
        let lower = language_tag.to_ascii_lowercase();
        let tag = LEGACY
            .iter()
            .find(|(legacy, _)| *legacy == lower)
            .map_or(language_tag, |(_, preferred)| preferred);
        let subtags: Vec<&str> = tag.split('-').collect();
        let mut i = 0;
        let mut locale = Locale::default();
        let next = |i: usize| subtags.get(i).copied();

        if let Some(language) = next(i).filter(|s| is_language(s)) {
            let mut language = language.to_ascii_lowercase();
            i += 1;
            if language.len() <= 3 {
                let mut extlangs = 0;
                while extlangs < 3
                    && let Some(extlang) = next(i).filter(|s| is_extlang(s))
                {
                    if extlangs == 0 {
                        // the first extlang is the language
                        language = extlang.to_ascii_lowercase();
                    }
                    extlangs += 1;
                    i += 1;
                }
            }
            locale.language = if language == "und" {
                String::new()
            } else {
                modern_language(language)
            };
            if let Some(script) = next(i).filter(|s| is_script(s)) {
                locale.script = title_case(script);
                i += 1;
            }
            if let Some(region) = next(i).filter(|s| is_region(s)) {
                locale.region = region.to_ascii_uppercase();
                i += 1;
            }
            let mut variants = Vec::new();
            while let Some(variant) = next(i).filter(|s| is_variant(s)) {
                variants.push(variant);
                i += 1;
            }
            locale.variant = variants.join("_");
            while let Some(singleton) = next(i).filter(|s| is_extension_singleton(s)) {
                let mut j = i + 1;
                let mut values = Vec::new();
                while let Some(v) = next(j).filter(|s| alphanum(s, 2, 8)) {
                    values.push(v.to_ascii_lowercase());
                    j += 1;
                }
                if values.is_empty() {
                    // an empty extension is ill-formed: stop before it
                    break;
                }
                let key = singleton.to_ascii_lowercase().chars().next().expect("one");
                // a repeated singleton is ill-formed: the first is kept
                if locale.extensions.contains_key(&key) {
                    break;
                }
                let value = values.join("-");
                let value = if key == 'u' {
                    canonical_unicode_extension(&value)
                } else {
                    value
                };
                locale.extensions.insert(key, value);
                i = j;
            }
        } else if next(i).is_none_or(|s| !is_private_use_prefix(s)) {
            // no language: nothing is well-formed
            return locale;
        }
        if next(i).is_some_and(is_private_use_prefix) {
            let mut j = i + 1;
            let mut values = Vec::new();
            while let Some(v) = next(j).filter(|s| alphanum(s, 1, 8)) {
                values.push(v.to_ascii_lowercase());
                j += 1;
            }
            if !values.is_empty() {
                // `x-lvariant-...` carries a variant BCP 47 cannot hold
                match values.iter().position(|v| v == "lvariant") {
                    Some(at) => {
                        let tail: Vec<&str> = subtags[i + 1 + at + 1..j].to_vec();
                        if !tail.is_empty() {
                            let tail = tail.join("_");
                            locale.variant = if locale.variant.is_empty() {
                                tail
                            } else {
                                format!("{}_{tail}", locale.variant)
                            };
                        }
                        if at > 0 {
                            locale.private_use = Some(values[..at].join("-"));
                        }
                    }
                    None => locale.private_use = Some(values.join("-")),
                }
            }
        }
        locale
    }

    /// `getLanguage()`.
    pub fn get_language(&self) -> &str {
        &self.language
    }

    /// `getScript()`.
    pub fn get_script(&self) -> &str {
        &self.script
    }

    /// `getCountry()`.
    pub fn get_country(&self) -> &str {
        &self.region
    }

    /// `getVariant()`.
    pub fn get_variant(&self) -> &str {
        &self.variant
    }

    /// `getExtensionKeys()`, sorted (the private use `x` among them).
    pub fn get_extension_keys(&self) -> Vec<char> {
        let mut keys: Vec<char> = self.extensions.keys().copied().collect();
        if self.private_use.is_some() {
            keys.push('x');
        }
        keys.sort_unstable();
        keys
    }

    /// `toLanguageTag()`: `und` for no language; a variant BCP 47 cannot
    /// hold goes into the private use, after `lvariant`.
    pub fn to_language_tag(&self) -> String {
        let mut parts = vec![if self.language.is_empty() {
            "und".to_string()
        } else {
            self.language.clone()
        }];
        if !self.script.is_empty() {
            parts.push(self.script.clone());
        }
        if !self.region.is_empty() {
            parts.push(self.region.clone());
        }
        let mut lvariant = Vec::new();
        if !self.variant.is_empty() {
            for v in self.variant.split('_') {
                if lvariant.is_empty() && is_variant(v) {
                    parts.push(v.to_string());
                } else {
                    lvariant.push(v.to_string());
                }
            }
        }
        for (key, value) in &self.extensions {
            parts.push(format!("{key}-{value}"));
        }
        let mut private_use = self.private_use.clone();
        if !lvariant.is_empty() {
            let tail = format!("lvariant-{}", lvariant.join("-"));
            private_use = Some(match private_use {
                Some(p) => format!("{p}-{tail}"),
                None => tail,
            });
        }
        if let Some(p) = private_use {
            // only a private use: no `und` before it
            if parts.len() == 1 && self.language.is_empty() {
                return format!("x-{p}");
            }
            parts.push(format!("x-{p}"));
        }
        parts.join("-")
    }
}

/// `IllformedLocaleException`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IllformedLocaleError(pub String);

impl fmt::Display for IllformedLocaleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for IllformedLocaleError {}

/// `Locale.Builder`, for the language, script and region.
#[derive(Debug, Clone, Default)]
pub struct LocaleBuilder {
    locale: Locale,
}

impl LocaleBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// `setLanguage(language)`: 2 to 8 letters; `None` or empty clears it.
    pub fn set_language(
        &mut self,
        language: Option<&str>,
    ) -> Result<&mut Self, IllformedLocaleError> {
        self.locale.language = match language.filter(|l| !l.is_empty()) {
            None => String::new(),
            Some(l) if is_language(l) => modern_language(l.to_ascii_lowercase()),
            Some(l) => {
                return Err(IllformedLocaleError(format!(
                    "Ill-formed language: {l} [at index 0]"
                )));
            }
        };
        Ok(self)
    }

    /// `setScript(script)`: 4 letters; `None` or empty clears it.
    pub fn set_script(&mut self, script: Option<&str>) -> Result<&mut Self, IllformedLocaleError> {
        self.locale.script = match script.filter(|s| !s.is_empty()) {
            None => String::new(),
            Some(s) if is_script(s) => title_case(s),
            Some(s) => {
                return Err(IllformedLocaleError(format!(
                    "Ill-formed script: {s} [at index 0]"
                )));
            }
        };
        Ok(self)
    }

    /// `setRegion(region)`: 2 letters or 3 digits; `None` or empty clears
    /// it.
    pub fn set_region(&mut self, region: Option<&str>) -> Result<&mut Self, IllformedLocaleError> {
        self.locale.region = match region.filter(|r| !r.is_empty()) {
            None => String::new(),
            Some(r) if is_region(r) => r.to_ascii_uppercase(),
            Some(r) => {
                return Err(IllformedLocaleError(format!(
                    "Ill-formed region: {r} [at index 0]"
                )));
            }
        };
        Ok(self)
    }

    /// `build()`.
    pub fn build(&self) -> Locale {
        self.locale.clone()
    }
}
