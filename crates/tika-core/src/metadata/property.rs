// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.Property` and `PropertyTypeException`.

use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock, PoisonError, RwLock};

use super::reserved::is_tika_native;

/// XMP property shape. Java `Property.PropertyType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PropertyType {
    Simple,
    Bag,
    Seq,
    Alt,
    Composite,
}

/// Value type. Java `Property.ValueType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ValueType {
    Boolean,
    OpenChoice,
    ClosedChoice,
    Date,
    Integer,
    Rational,
    Real,
    Text,
    Uri,
    Property,
    Json,
}

impl fmt::Display for PropertyType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Simple => "SIMPLE",
            Self::Bag => "BAG",
            Self::Seq => "SEQ",
            Self::Alt => "ALT",
            Self::Composite => "COMPOSITE",
        })
    }
}

impl fmt::Display for ValueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Boolean => "BOOLEAN",
            Self::OpenChoice => "OPEN_CHOICE",
            Self::ClosedChoice => "CLOSED_CHOICE",
            Self::Date => "DATE",
            Self::Integer => "INTEGER",
            Self::Rational => "RATIONAL",
            Self::Real => "REAL",
            Self::Text => "TEXT",
            Self::Uri => "URI",
            Self::Property => "PROPERTY",
            Self::Json => "JSON",
        })
    }
}

/// Messages of Java's `PropertyTypeException` (an `IllegalArgumentException`).
/// tika-rs panics with these, per `docs/architecture.md`.
pub(crate) mod type_error {
    use super::{PropertyType, ValueType};

    pub fn expected_property_type(expected: PropertyType, found: PropertyType) -> String {
        format!("Expected a property of type {expected}, but received {found}")
    }
    pub fn expected_value_type(expected: ValueType, found: ValueType) -> String {
        format!("Expected a property with a {expected} value, but received a {found}")
    }
    pub fn unsupported(t: PropertyType) -> String {
        if t != PropertyType::Composite {
            format!("{t} is not supported")
        } else {
            "Composite Properties must not include other Composite Properties as either \
             Primary or Secondary"
                .to_string()
        }
    }
}

struct Inner {
    name: String,
    internal: bool,
    property_type: PropertyType,
    value_type: ValueType,
    choices: Option<BTreeSet<String>>,
    /// `None` means "this property is its own primary".
    primary: Option<Property>,
    secondary: Option<Vec<Property>>,
}

/// A typed metadata key. Cheap to clone (shared handle).
///
/// Equality, ordering and hashing use the name, as in Java; [`Property::same`]
/// is Java's reference identity (`assertSame`).
#[derive(Clone)]
pub struct Property(Arc<Inner>);

static PROPERTIES: LazyLock<RwLock<HashMap<String, Property>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

impl Property {
    fn build(
        name: &str,
        internal: bool,
        property_type: PropertyType,
        value_type: ValueType,
        choices: Option<&[&str]>,
        register: bool,
    ) -> Property {
        let p = Property(Arc::new(Inner {
            name: name.to_string(),
            internal,
            property_type,
            value_type,
            choices: choices.map(|c| c.iter().map(|s| s.to_string()).collect()),
            primary: None,
            secondary: None,
        }));
        if register {
            let mut reg = PROPERTIES.write().unwrap_or_else(PoisonError::into_inner);
            match reg.get(name) {
                None => {
                    reg.insert(name.to_string(), p.clone());
                }
                // First registration wins, as in Java.
                Some(incumbent)
                    if incumbent.property_type() != property_type
                        || incumbent.value_type() != value_type =>
                {
                    log::warn!(
                        "Property registration collision for '{name}': keeping {}/{}, dropping \
                         {property_type}/{value_type} -- two declarations claim this name",
                        incumbent.property_type(),
                        incumbent.value_type()
                    );
                }
                Some(_) => {}
            }
        }
        p
    }

    fn public(
        name: &str,
        internal: bool,
        pt: PropertyType,
        vt: ValueType,
        choices: Option<&[&str]>,
    ) -> Property {
        require_not_reserved(name);
        Self::build(name, internal, pt, vt, choices, true)
    }

    fn reserved(
        name: &str,
        internal: bool,
        pt: PropertyType,
        vt: ValueType,
        choices: Option<&[&str]>,
    ) -> Property {
        require_reserved(name);
        Self::build(name, internal, pt, vt, choices, true)
    }

    /// A property that is never put in the global registry (Java
    /// `mintUnregistered`, package-private there). No reserved-name checks.
    #[doc(hidden)]
    pub fn mint_unregistered(
        name: &str,
        internal: bool,
        property_type: PropertyType,
        value_type: ValueType,
        choices: Option<&[&str]>,
    ) -> Property {
        Self::build(name, internal, property_type, value_type, choices, false)
    }

    /// The registered property for `key`, if any. Built-in constants are
    /// always registered, whether or not code has touched them yet.
    pub fn get(key: &str) -> Option<Property> {
        super::ensure_builtins();
        PROPERTIES
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
            .cloned()
    }

    /// Java `getPropertyType(String)`.
    pub fn get_property_type(key: &str) -> Option<PropertyType> {
        Self::get(key).map(|p| p.property_type())
    }

    /// Registered properties whose name starts with `prefix + ":"`, sorted.
    pub fn get_properties(prefix: &str) -> BTreeSet<Property> {
        super::ensure_builtins();
        let p = format!("{prefix}:");
        PROPERTIES
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|(k, _)| k.starts_with(&p))
            .map(|(_, v)| v.clone())
            .collect()
    }

    // ---- public factories (reject the reserved tk:/X-TIKA: namespace) ----

    pub fn internal_boolean(name: &str) -> Property {
        Self::public(name, true, PropertyType::Simple, ValueType::Boolean, None)
    }
    pub fn internal_closed_choice(name: &str, choices: &[&str]) -> Property {
        Self::public(
            name,
            true,
            PropertyType::Simple,
            ValueType::ClosedChoice,
            Some(choices),
        )
    }
    pub fn internal_date(name: &str) -> Property {
        Self::public(name, true, PropertyType::Simple, ValueType::Date, None)
    }
    pub fn internal_date_bag(name: &str) -> Property {
        Self::public(name, true, PropertyType::Bag, ValueType::Date, None)
    }
    pub fn internal_integer(name: &str) -> Property {
        Self::public(name, true, PropertyType::Simple, ValueType::Integer, None)
    }
    pub fn internal_integer_sequence(name: &str) -> Property {
        Self::public(name, true, PropertyType::Seq, ValueType::Integer, None)
    }
    pub fn internal_rational(name: &str) -> Property {
        Self::public(name, true, PropertyType::Simple, ValueType::Rational, None)
    }
    pub fn internal_json(name: &str) -> Property {
        Self::public(name, true, PropertyType::Simple, ValueType::Json, None)
    }
    pub fn internal_open_choice(name: &str, choices: &[&str]) -> Property {
        Self::public(
            name,
            true,
            PropertyType::Simple,
            ValueType::OpenChoice,
            Some(choices),
        )
    }
    pub fn internal_real(name: &str) -> Property {
        Self::public(name, true, PropertyType::Simple, ValueType::Real, None)
    }
    pub fn internal_text(name: &str) -> Property {
        Self::public(name, true, PropertyType::Simple, ValueType::Text, None)
    }
    pub fn internal_text_bag(name: &str) -> Property {
        Self::public(name, true, PropertyType::Bag, ValueType::Text, None)
    }
    pub fn internal_uri(name: &str) -> Property {
        Self::public(name, true, PropertyType::Simple, ValueType::Uri, None)
    }
    pub fn external_closed_choice(name: &str, choices: &[&str]) -> Property {
        Self::public(
            name,
            false,
            PropertyType::Simple,
            ValueType::ClosedChoice,
            Some(choices),
        )
    }
    pub fn external_open_choice(name: &str, choices: &[&str]) -> Property {
        Self::public(
            name,
            false,
            PropertyType::Simple,
            ValueType::OpenChoice,
            Some(choices),
        )
    }
    pub fn external_date(name: &str) -> Property {
        Self::public(name, false, PropertyType::Simple, ValueType::Date, None)
    }
    pub fn external_real(name: &str) -> Property {
        Self::public(name, false, PropertyType::Simple, ValueType::Real, None)
    }
    pub fn external_real_seq(name: &str) -> Property {
        Self::public(name, false, PropertyType::Seq, ValueType::Real, None)
    }
    pub fn external_integer_sequence(name: &str) -> Property {
        Self::public(name, false, PropertyType::Seq, ValueType::Integer, None)
    }
    pub fn external_integer(name: &str) -> Property {
        Self::public(name, false, PropertyType::Simple, ValueType::Integer, None)
    }
    pub fn external_boolean(name: &str) -> Property {
        Self::public(name, false, PropertyType::Simple, ValueType::Boolean, None)
    }
    pub fn external_boolean_seq(name: &str) -> Property {
        Self::public(name, false, PropertyType::Seq, ValueType::Boolean, None)
    }
    pub fn external_text(name: &str) -> Property {
        Self::public(name, false, PropertyType::Simple, ValueType::Text, None)
    }
    pub fn external_text_bag(name: &str) -> Property {
        Self::public(name, false, PropertyType::Bag, ValueType::Text, None)
    }

    // ---- reserved factories (tk:/X-TIKA: only; package-private in Java) ----

    pub fn reserved_internal_boolean(name: &str) -> Property {
        Self::reserved(name, true, PropertyType::Simple, ValueType::Boolean, None)
    }
    pub fn reserved_internal_closed_choice(name: &str, choices: &[&str]) -> Property {
        Self::reserved(
            name,
            true,
            PropertyType::Simple,
            ValueType::ClosedChoice,
            Some(choices),
        )
    }
    pub fn reserved_internal_date(name: &str) -> Property {
        Self::reserved(name, true, PropertyType::Simple, ValueType::Date, None)
    }
    pub fn reserved_internal_date_bag(name: &str) -> Property {
        Self::reserved(name, true, PropertyType::Bag, ValueType::Date, None)
    }
    pub fn reserved_internal_integer(name: &str) -> Property {
        Self::reserved(name, true, PropertyType::Simple, ValueType::Integer, None)
    }
    pub fn reserved_internal_integer_sequence(name: &str) -> Property {
        Self::reserved(name, true, PropertyType::Seq, ValueType::Integer, None)
    }
    pub fn reserved_internal_rational(name: &str) -> Property {
        Self::reserved(name, true, PropertyType::Simple, ValueType::Rational, None)
    }
    pub fn reserved_internal_json(name: &str) -> Property {
        Self::reserved(name, true, PropertyType::Simple, ValueType::Json, None)
    }
    pub fn reserved_internal_text(name: &str) -> Property {
        Self::reserved(name, true, PropertyType::Simple, ValueType::Text, None)
    }
    pub fn reserved_internal_text_bag(name: &str) -> Property {
        Self::reserved(name, true, PropertyType::Bag, ValueType::Text, None)
    }
    pub fn reserved_external_real(name: &str) -> Property {
        Self::reserved(name, false, PropertyType::Simple, ValueType::Real, None)
    }
    pub fn reserved_external_real_seq(name: &str) -> Property {
        Self::reserved(name, false, PropertyType::Seq, ValueType::Real, None)
    }
    pub fn reserved_external_integer(name: &str) -> Property {
        Self::reserved(name, false, PropertyType::Simple, ValueType::Integer, None)
    }
    pub fn reserved_external_boolean(name: &str) -> Property {
        Self::reserved(name, false, PropertyType::Simple, ValueType::Boolean, None)
    }
    pub fn reserved_external_text(name: &str) -> Property {
        Self::reserved(name, false, PropertyType::Simple, ValueType::Text, None)
    }
    pub fn reserved_external_text_bag(name: &str) -> Property {
        Self::reserved(name, false, PropertyType::Bag, ValueType::Text, None)
    }

    /// A composite: writes go to `primary` and to every `secondary`.
    /// Not registered (the primary is). Panics if any part is composite.
    pub fn composite(primary: &Property, secondary: &[Property]) -> Property {
        if primary.property_type() == PropertyType::Composite {
            panic!("{}", type_error::unsupported(primary.property_type()));
        }
        for s in secondary {
            if s.property_type() == PropertyType::Composite {
                panic!("{}", type_error::unsupported(s.property_type()));
            }
        }
        Property(Arc::new(Inner {
            name: primary.name().to_string(),
            internal: primary.is_internal(),
            property_type: PropertyType::Composite,
            value_type: ValueType::Property,
            choices: primary.choices().cloned(),
            primary: Some(primary.clone()),
            secondary: Some(secondary.to_vec()),
        }))
    }

    pub fn name(&self) -> &str {
        &self.0.name
    }
    pub fn is_internal(&self) -> bool {
        self.0.internal
    }
    pub fn is_external(&self) -> bool {
        !self.0.internal
    }
    pub fn is_multi_value_permitted(&self) -> bool {
        match self.0.property_type {
            PropertyType::Bag | PropertyType::Seq | PropertyType::Alt => true,
            PropertyType::Composite => self.primary_property().is_multi_value_permitted(),
            PropertyType::Simple => false,
        }
    }
    pub fn property_type(&self) -> PropertyType {
        self.0.property_type
    }
    pub fn value_type(&self) -> ValueType {
        self.0.value_type
    }
    pub fn choices(&self) -> Option<&BTreeSet<String>> {
        self.0.choices.as_ref()
    }
    /// The primary property: `self` unless composite.
    pub fn primary_property(&self) -> &Property {
        self.0.primary.as_ref().unwrap_or(self)
    }
    pub fn secondary_extract_properties(&self) -> Option<&[Property]> {
        self.0.secondary.as_deref()
    }
    /// Java reference identity (`==` / `assertSame`).
    pub fn same(&self, other: &Property) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

fn require_not_reserved(name: &str) {
    if is_tika_native(name) {
        panic!(
            "'{name}' is in the reserved Tika-native namespace (tk:/X-TIKA:); it cannot be \
             minted via a public Property factory. Curated tk: constants belong in \
             tika_core::metadata and mint via the reserved_* factories. If you are declaring \
             your own Property constant, use your own namespace instead of tk:/X-TIKA:."
        );
    }
}

fn require_reserved(name: &str) {
    if !is_tika_native(name) {
        panic!(
            "'{name}' is not in the reserved Tika-native namespace (tk:/X-TIKA:); use a public \
             Property factory instead of the reserved_* path."
        );
    }
}

impl PartialEq for Property {
    fn eq(&self, other: &Self) -> bool {
        self.0.name == other.0.name
    }
}
impl Eq for Property {}
impl Hash for Property {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.name.hash(state);
    }
}
impl PartialOrd for Property {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Property {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.name.cmp(&other.0.name)
    }
}
impl fmt::Display for Property {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.name)
    }
}
impl fmt::Debug for Property {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Property({:?}, {}/{})",
            self.0.name, self.0.property_type, self.0.value_type
        )
    }
}
