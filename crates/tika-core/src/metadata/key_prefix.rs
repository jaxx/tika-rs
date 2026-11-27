// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.KeyPrefix`.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, LazyLock, PoisonError, RwLock};

use super::reserved::is_tika_native;

/// Where keys under a prefix come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Provenance {
    /// Names derived from the document (e.g. user-defined properties).
    File,
    /// Names chosen by a tool.
    Tool,
}

const TRAILING_DELIMITERS: [char; 2] = [':', '-'];

#[derive(Debug)]
struct Inner {
    prefix: String,
    provenance: Provenance,
    description: String,
}

/// A declared key prefix for document-derived metadata names, used with
/// `Metadata::add_prefixed`. Declaration-time constants; cheap to clone.
#[derive(Clone)]
pub struct KeyPrefix(Arc<Inner>);

static REGISTRY: LazyLock<RwLock<HashMap<String, KeyPrefix>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

impl KeyPrefix {
    fn new(prefix: &str, provenance: Provenance, description: &str) -> KeyPrefix {
        if prefix.is_empty() {
            panic!("KeyPrefix prefix must not be null or empty");
        }
        if is_tika_native(prefix) {
            panic!(
                "'{prefix}' is in the reserved Tika-native namespace (tk:/X-TIKA:); it cannot \
                 be a KeyPrefix"
            );
        }
        if !prefix.ends_with(TRAILING_DELIMITERS) {
            panic!("'{prefix}' must end with one of [:, -]");
        }
        KeyPrefix(Arc::new(Inner {
            prefix: prefix.to_string(),
            provenance,
            description: description.to_string(),
        }))
    }

    fn register(fresh: KeyPrefix) -> KeyPrefix {
        // Decide under the lock, panic after releasing it (a panic while
        // holding it would poison the registry for every later caller).
        let outcome = {
            let mut reg = REGISTRY.write().unwrap_or_else(PoisonError::into_inner);
            match reg.get(fresh.prefix()) {
                None => {
                    reg.insert(fresh.prefix().to_string(), fresh.clone());
                    Some(fresh.clone())
                }
                Some(incumbent)
                    if incumbent.provenance() == fresh.provenance()
                        && incumbent.description() == fresh.description() =>
                {
                    Some(incumbent.clone())
                }
                Some(_) => None,
            }
        };
        match outcome {
            Some(k) => k,
            None => panic!(
                "KeyPrefix '{}' is already registered with different provenance/description; \
                 another library may already own this prefix. KeyPrefix instances are \
                 declaration-time constants (never from document-derived text, never per-parse).",
                fresh.prefix()
            ),
        }
    }

    /// Declare a prefix for names derived from the document.
    pub fn file(prefix: &str, description: &str) -> KeyPrefix {
        Self::register(Self::new(prefix, Provenance::File, description))
    }

    /// Declare a prefix for names chosen by a tool.
    pub fn tool(prefix: &str, description: &str) -> KeyPrefix {
        Self::register(Self::new(prefix, Provenance::Tool, description))
    }

    pub fn get(prefix: &str) -> Option<KeyPrefix> {
        super::ensure_builtins();
        REGISTRY
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(prefix)
            .cloned()
    }

    /// All registered prefixes (unordered, as in Java).
    pub fn registered() -> Vec<KeyPrefix> {
        super::ensure_builtins();
        REGISTRY
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .cloned()
            .collect()
    }

    /// `prefix + suffix`; panics on an empty suffix.
    pub fn key(&self, suffix: &str) -> String {
        if suffix.is_empty() {
            panic!("KeyPrefix key suffix must not be null or empty");
        }
        format!("{}{suffix}", self.0.prefix)
    }

    pub fn prefix(&self) -> &str {
        &self.0.prefix
    }
    pub fn provenance(&self) -> Provenance {
        self.0.provenance
    }
    pub fn description(&self) -> &str {
        &self.0.description
    }
    /// Java reference identity.
    pub fn same(&self, other: &KeyPrefix) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Display for KeyPrefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.prefix)
    }
}
impl fmt::Debug for KeyPrefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "KeyPrefix({:?}, {:?})", self.0.prefix, self.0.provenance)
    }
}
