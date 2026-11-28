// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.serialization.MetadataValueTypes`: the value
//! types of metadata keys, for typed JSON output.
//!
//! The `Property` registry knows the keys this process declares. A pipes
//! parent serializes metadata from parsers it never loads, so a fork
//! reports the types of the keys it wrote ([`describe`]) and the parent
//! records them ([`learn`]) before serializing.

use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, RwLock};

use tika_core::metadata::{Metadata, Property, ValueType};

/// Bounds what a misbehaving fork can add.
pub const MAX_LEARNED: usize = 10_000;

static LEARNED: LazyLock<RwLock<HashMap<String, ValueType>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

fn typed(t: ValueType) -> bool {
    matches!(
        t,
        ValueType::Boolean | ValueType::Integer | ValueType::Real | ValueType::Json
    )
}

/// The key's type from its `Property` declaration, else as a fork
/// reported it, else `None`.
pub fn get(key: &str) -> Option<ValueType> {
    match Property::get(key) {
        Some(p) => Some(p.value_type()),
        None => LEARNED.read().unwrap().get(key).copied(),
    }
}

/// The keys in the list that typed output writes as other than strings,
/// with their types (sorted by key, as Java's `TreeMap` of ASCII names).
pub fn describe(metadata_list: &[Metadata]) -> BTreeMap<String, ValueType> {
    let mut types = BTreeMap::new();
    for metadata in metadata_list {
        for name in metadata.names() {
            if let Some(t) = get(name).filter(|t| typed(*t)) {
                types.insert(name.to_string(), t);
            }
        }
    }
    types
}

/// Java `ValueType.valueOf`.
fn value_of(name: &str) -> Option<ValueType> {
    [
        ValueType::Boolean,
        ValueType::OpenChoice,
        ValueType::ClosedChoice,
        ValueType::Date,
        ValueType::Integer,
        ValueType::Rational,
        ValueType::Real,
        ValueType::Text,
        ValueType::Uri,
        ValueType::Property,
        ValueType::Json,
    ]
    .into_iter()
    .find(|t| t.to_string() == name)
}

/// Records a type a fork reported. Ignored when this process declares the
/// key itself, it is already learned, the type name is unknown or written
/// as a string, or the cap is reached.
pub fn learn(key: &str, type_name: &str) {
    if Property::get(key).is_some() {
        return;
    }
    let mut learned = LEARNED.write().unwrap();
    if learned.len() >= MAX_LEARNED {
        return;
    }
    if let Some(t) = value_of(type_name).filter(|t| typed(*t)) {
        learned.entry(key.to_string()).or_insert(t);
    }
}
