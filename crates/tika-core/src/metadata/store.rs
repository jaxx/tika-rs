// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.Metadata`.

use std::fmt;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::num::ParseIntError;
use std::sync::LazyLock;

use super::key_prefix::KeyPrefix;
use super::property::{Property, PropertyType, ValueType, type_error};
use super::reserved::is_tika_native;
use super::write_limiter::{AcceptAllLimiter, MetadataData, MetadataWriteLimiter};
use crate::java::time::Instant;
use crate::java::{java_double_to_string, java_is_blank, java_len, java_trim};
use crate::utils::date_utils::format_date;
use crate::utils::tika_dates::{self, ParsedDate};

/// Anything usable as a metadata name for reads: `&str`, `String`, `Property`.
pub trait MetadataKey {
    fn key_name(&self) -> &str;
}
impl MetadataKey for str {
    fn key_name(&self) -> &str {
        self
    }
}
impl MetadataKey for String {
    fn key_name(&self) -> &str {
        self
    }
}
impl MetadataKey for Property {
    fn key_name(&self) -> &str {
        self.name()
    }
}
impl MetadataKey for LazyLock<Property> {
    fn key_name(&self) -> &str {
        self.name()
    }
}

/// A multi-valued metadata map.
///
/// Reads take any [`MetadataKey`]. Writes come in two families with the Java
/// semantics: by [`Property`] (`set`, `add`, typed setters; composites fan
/// out; reserved `tk:` keys allowed) and by raw name (`set_str`, `add_str`;
/// reserved keys panic — use `*_trusted`, `reconstruct` or `add_prefixed`).
///
/// Java's unchecked exceptions (`IllegalArgumentException`,
/// `PropertyTypeException`) are panics with the same messages.
pub struct Metadata {
    data: MetadataData,
    limiter: Box<dyn MetadataWriteLimiter>,
    prefix_route_names: usize,
    prefix_route_flood_warned: bool,
}

impl Default for Metadata {
    fn default() -> Self {
        Self::new()
    }
}

impl Clone for Metadata {
    fn clone(&self) -> Self {
        Metadata {
            data: self.data.clone(),
            limiter: self.limiter.box_clone(),
            prefix_route_names: self.prefix_route_names,
            prefix_route_flood_warned: self.prefix_route_flood_warned,
        }
    }
}

fn require_simple(p: &Property) {
    let t = p.primary_property().property_type();
    if t != PropertyType::Simple {
        panic!(
            "{}",
            type_error::expected_property_type(PropertyType::Simple, t)
        );
    }
}

fn require_seq(p: &Property) {
    let t = p.primary_property().property_type();
    if t != PropertyType::Seq {
        panic!(
            "{}",
            type_error::expected_property_type(PropertyType::Seq, t)
        );
    }
}

fn require_value(p: &Property, expected: ValueType, allowed: &[ValueType]) {
    let v = p.primary_property().value_type();
    if !allowed.contains(&v) {
        panic!("{}", type_error::expected_value_type(expected, v));
    }
}

/// Typed getters return `None` unless the primary is SIMPLE of an allowed type.
fn simple_of(p: &Property, allowed: &[ValueType]) -> bool {
    let pp = p.primary_property();
    pp.property_type() == PropertyType::Simple && allowed.contains(&pp.value_type())
}

/// Java `Double.valueOf` for the decimal forms Tika stores: trims, accepts
/// `NaN`/`Infinity` (exact case) and a trailing `f/F/d/D`. Hex floats are
/// not supported.
fn java_parse_double(v: &str) -> Option<f64> {
    let s = java_trim(v);
    let (sign, body) = match s.strip_prefix('-') {
        Some(b) => (-1.0, b),
        None => (1.0, s.strip_prefix('+').unwrap_or(s)),
    };
    match body {
        "NaN" => return Some(f64::NAN),
        "Infinity" => return Some(sign * f64::INFINITY),
        _ => {}
    }
    let body = body.strip_suffix(['f', 'F', 'd', 'D']).unwrap_or(body);
    if body.is_empty()
        || !body
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'))
    {
        return None;
    }
    body.parse::<f64>().ok().map(|x| sign * x)
}

impl Metadata {
    /// Java `MAX_PREFIX_ROUTE_NAME_LENGTH` (UTF-16 units).
    pub const MAX_PREFIX_ROUTE_NAME_LENGTH: usize = 1024;
    /// Java `MAX_PREFIX_ROUTE_NAMES`: distinct names `add_prefixed` may create.
    pub const MAX_PREFIX_ROUTE_NAMES: usize = 10_000;

    pub fn new() -> Self {
        Self::with_limiter(Box::new(AcceptAllLimiter))
    }

    /// `Metadata.newInstance(context)`: limited by the context's
    /// write-limiter factory, if it has one.
    pub fn new_instance(context: Option<&crate::parser::ParseContext>) -> Self {
        match context.and_then(|c| c.get::<crate::parser::WriteLimiterFactory>()) {
            Some(factory) => Self::with_limiter(factory.new_instance()),
            None => Self::new(),
        }
    }

    pub fn with_limiter(limiter: Box<dyn MetadataWriteLimiter>) -> Self {
        Metadata {
            data: MetadataData::new(),
            limiter,
            prefix_route_names: 0,
            prefix_route_flood_warned: false,
        }
    }

    // ---- reads ----

    pub fn is_multi_valued<K: MetadataKey + ?Sized>(&self, key: &K) -> bool {
        self.get_values(key).len() > 1
    }

    /// Names in insertion order (Java's `HashMap` order is unspecified).
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.data.keys().map(String::as_str)
    }

    /// Names in Java's `names()` order: `HashMap` bucket order, for output
    /// that must match Java (the XHTML `<meta>` list). The table is sized
    /// from the current names (Java's never shrinks after a removal).
    pub fn java_names(&self) -> Vec<&str> {
        let mut m = crate::java::util::JavaHashMap::new();
        for name in self.names() {
            m.put(name, name);
        }
        m.iter().map(|(_, name)| *name).collect()
    }

    /// First value.
    pub fn get<K: MetadataKey + ?Sized>(&self, key: &K) -> Option<&str> {
        self.get_values(key).first().map(String::as_str)
    }

    /// All values; empty if unset.
    pub fn get_values<K: MetadataKey + ?Sized>(&self, key: &K) -> &[String] {
        self.data
            .get(key.key_name())
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub fn get_int(&self, p: &Property) -> Option<i32> {
        if !simple_of(p, &[ValueType::Integer]) {
            return None;
        }
        self.get(p)?.parse().ok()
    }

    pub fn get_long(&self, p: &Property) -> Option<i64> {
        if !simple_of(p, &[ValueType::Integer, ValueType::Real]) {
            return None;
        }
        self.get(p)?.parse().ok()
    }

    pub fn get_bool(&self, p: &Property) -> Option<bool> {
        if !simple_of(p, &[ValueType::Boolean]) {
            return None;
        }
        let v = self.get(p)?;
        if v.eq_ignore_ascii_case("true") {
            Some(true)
        } else if v.eq_ignore_ascii_case("false") {
            Some(false)
        } else {
            None
        }
    }

    pub fn get_double(&self, p: &Property) -> Option<f64> {
        if !simple_of(p, &[ValueType::Real, ValueType::Rational]) {
            return None;
        }
        java_parse_double(self.get(p)?)
    }

    /// First value of a SIMPLE DATE property, read with `TikaDates`: a
    /// zone-less value is UTC (there is no JVM default zone), a date-only one
    /// midday UTC. Partial dates, garbage and years outside
    /// `TikaDates::MIN_YEAR..=MAX_YEAR` give `None`. (Java returns a `Date`.)
    pub fn get_date(&self, p: &Property) -> Option<Instant> {
        if !simple_of(p, &[ValueType::Date]) {
            return None;
        }
        tika_dates::parse(self.get(p)?)
            .filter(ParsedDate::is_full_precision)
            .map(|d| d.to_instant())
    }

    /// Values of an INTEGER SEQ property. Panics on a type mismatch; an
    /// unparsable value is an `Err` (Java throws `NumberFormatException`).
    pub fn get_int_values(&self, p: &Property) -> Result<Vec<i32>, ParseIntError> {
        require_seq(p);
        require_value(p, ValueType::Integer, &[ValueType::Integer]);
        self.get_values(p).iter().map(|v| v.parse()).collect()
    }

    /// Values of an INTEGER or REAL SEQ property, as `get_int_values`.
    pub fn get_long_values(&self, p: &Property) -> Result<Vec<i64>, ParseIntError> {
        require_seq(p);
        require_value(
            p,
            ValueType::Integer,
            &[ValueType::Integer, ValueType::Real],
        );
        self.get_values(p).iter().map(|v| v.parse()).collect()
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn remove<K: MetadataKey + ?Sized>(&mut self, key: &K) {
        self.data.shift_remove(key.key_name());
    }

    // ---- raw-name writes ----

    /// Append a value under a raw name. Panics for reserved (`tk:`) names.
    pub fn add_str<'a>(&mut self, name: &str, value: impl Into<Option<&'a str>>) {
        check_not_reserved(name);
        self.add_trusted(name, value);
    }

    /// Append without the reserved-name guard.
    pub fn add_trusted<'a>(&mut self, name: &str, value: impl Into<Option<&'a str>>) {
        // Java `StringUtils.wellFormed` repairs lone UTF-16 surrogates; a Rust
        // `str` cannot hold one, so it is a no-op here.
        self.limiter.add(name, value.into(), &mut self.data);
    }

    /// Replace the values under a raw name; `None` removes it. Panics for a
    /// reserved name with a value.
    pub fn set_str<'a>(&mut self, name: &str, value: impl Into<Option<&'a str>>) {
        let value = value.into();
        if value.is_some() {
            check_not_reserved(name);
        }
        self.set_trusted(name, value);
    }

    /// Replace without the reserved-name guard.
    pub fn set_trusted<'a>(&mut self, name: &str, value: impl Into<Option<&'a str>>) {
        self.limiter.set(name, value.into(), &mut self.data);
    }

    /// Java `set(String, String[])`: remove, then append each via the limiter.
    fn set_values_raw<S: AsRef<str>>(&mut self, name: &str, values: &[S]) {
        self.data.shift_remove(name);
        for v in values {
            self.add_trusted(name, v.as_ref());
        }
    }

    /// Append a document-derived name under a declared [`KeyPrefix`].
    /// Hostile names (blank, too long, too many distinct) are skipped with a
    /// warning, never fatal.
    pub fn add_prefixed<'a>(
        &mut self,
        prefix: &KeyPrefix,
        name: &str,
        value: impl Into<Option<&'a str>>,
    ) {
        let Some(value) = value.into() else {
            return;
        };
        if java_is_blank(name) {
            log::warn!("skipping '{prefix}' write: blank source-derived name");
            return;
        }
        let len = java_len(name);
        if len > Self::MAX_PREFIX_ROUTE_NAME_LENGTH {
            log::warn!(
                "skipping '{prefix}' write: source-derived name length {len} exceeds {}",
                Self::MAX_PREFIX_ROUTE_NAME_LENGTH
            );
            return;
        }
        let key = prefix.key(name);
        if !self.data.contains_key(&key) {
            if self.prefix_route_names >= Self::MAX_PREFIX_ROUTE_NAMES {
                if !self.prefix_route_flood_warned {
                    self.prefix_route_flood_warned = true;
                    log::warn!(
                        "skipping new prefix-route names: more than {} distinct names",
                        Self::MAX_PREFIX_ROUTE_NAMES
                    );
                }
                return;
            }
            self.prefix_route_names += 1;
        }
        self.add_str(&key, value);
    }

    /// [`add_prefixed`](Self::add_prefixed) for a source-typed date (e.g. an
    /// OLE `VT_DATE` custom property), stored in the canonical form of
    /// `DateUtils::format_date`. An instant outside Java `Date`'s
    /// millisecond range is skipped with a warning; `None` is a no-op.
    /// (Java `add(KeyPrefix, String, Instant)`.)
    pub fn add_prefixed_instant(
        &mut self,
        prefix: &KeyPrefix,
        name: &str,
        value: impl Into<Option<Instant>>,
    ) {
        let Some(value) = value.into() else {
            return;
        };
        // Java: Date.from(instant) throws for instants beyond epoch-millis.
        let Some(millis) = value.to_epoch_milli() else {
            log::warn!("skipping '{prefix}{name}' write: unrepresentable instant");
            return;
        };
        let formatted = format_date(Instant::of_epoch_milli(millis));
        self.add_prefixed(prefix, name, formatted.as_str());
    }

    /// Re-create a stored value (e.g. deserialisation): reserved names go
    /// through their registered `Property` if there is one, else the trusted
    /// path; other names through the raw-name path.
    pub fn reconstruct(&mut self, name: &str, value: &str, append: bool) {
        if is_tika_native(name) {
            match Property::get(name) {
                Some(p) if append => self.add(&p, value),
                Some(p) => self.set(&p, value),
                None if append => self.add_trusted(name, value),
                None => self.set_trusted(name, value),
            }
        } else if append {
            self.add_str(name, value);
        } else {
            self.set_str(name, value);
        }
    }

    /// Copy every key of `other`, replacing this map's values for that key.
    pub fn put_all(&mut self, other: &Metadata) {
        for (name, vals) in &other.data {
            let Some((first, rest)) = vals.split_first() else {
                continue;
            };
            self.reconstruct(name, first, false);
            for v in rest {
                self.reconstruct(name, v, true);
            }
        }
    }

    // ---- property writes ----

    /// Append a value. Composites write to primary and secondaries. Panics
    /// when a second value is added to a single-valued property.
    pub fn add(&mut self, p: &Property, value: &str) {
        if p.property_type() == PropertyType::Composite {
            self.add(p.primary_property(), value);
            for s in p.secondary_extract_properties().unwrap_or(&[]) {
                self.add(s, value);
            }
        } else if !self.data.contains_key(p.name()) {
            self.set(p, value);
        } else if p.is_multi_value_permitted() {
            self.add_trusted(p.name(), value);
        } else {
            panic!("{} : {}", p.name(), p.property_type());
        }
    }

    /// Replace the value; `None` removes. Composites fan out.
    pub fn set<'a>(&mut self, p: &Property, value: impl Into<Option<&'a str>>) {
        let value = value.into();
        if p.property_type() == PropertyType::Composite {
            self.set(p.primary_property(), value);
            for s in p.secondary_extract_properties().unwrap_or(&[]) {
                self.set(s, value);
            }
        } else {
            self.set_trusted(p.name(), value);
        }
    }

    /// Replace all values. Composites fan out.
    pub fn set_values<S: AsRef<str>>(&mut self, p: &Property, values: &[S]) {
        if p.property_type() == PropertyType::Composite {
            self.set_values(p.primary_property(), values);
            for s in p.secondary_extract_properties().unwrap_or(&[]) {
                self.set_values(s, values);
            }
        } else {
            self.set_values_raw(p.name(), values);
        }
    }

    /// Panics unless `p` is a SIMPLE INTEGER property.
    pub fn set_int(&mut self, p: &Property, value: i32) {
        require_simple(p);
        require_value(p, ValueType::Integer, &[ValueType::Integer]);
        self.set(p, value.to_string().as_str());
    }

    /// Panics unless `p` is a SIMPLE INTEGER or REAL property.
    pub fn set_long(&mut self, p: &Property, value: i64) {
        require_simple(p);
        require_value(p, ValueType::Real, &[ValueType::Real, ValueType::Integer]);
        self.set(p, value.to_string().as_str());
    }

    /// Panics unless `p` is a SIMPLE BOOLEAN property.
    pub fn set_bool(&mut self, p: &Property, value: bool) {
        require_simple(p);
        require_value(p, ValueType::Boolean, &[ValueType::Boolean]);
        self.set(p, if value { "true" } else { "false" });
    }

    /// Panics unless `p` is REAL or RATIONAL. Formats like Java
    /// `Double.toString`.
    pub fn set_double(&mut self, p: &Property, value: f64) {
        // Java checks only the value type here, not SIMPLE.
        require_value(p, ValueType::Real, &[ValueType::Real, ValueType::Rational]);
        self.set(p, java_double_to_string(value).as_str());
    }

    /// Panics unless `p` is an INTEGER SEQ property.
    pub fn add_int(&mut self, p: &Property, value: i32) {
        require_seq(p);
        require_value(p, ValueType::Integer, &[ValueType::Integer]);
        self.add(p, &value.to_string());
    }

    /// Set a SIMPLE DATE property to `DateUtils::format_date(date)`; `None`
    /// removes. Panics on any other property type. (Java `set(Property,
    /// Date)` and `set(Property, Calendar)`.)
    pub fn set_date(&mut self, p: &Property, date: impl Into<Option<Instant>>) {
        require_simple(p);
        require_value(p, ValueType::Date, &[ValueType::Date]);
        let formatted = date.into().map(format_date);
        self.set(p, formatted.as_deref());
    }

    /// Add a date value; panics unless `p` is DATE-valued (any cardinality).
    /// (Java `add(Property, Calendar)`; a null calendar is not ported.)
    pub fn add_date(&mut self, p: &Property, date: Instant) {
        require_value(p, ValueType::Date, &[ValueType::Date]);
        self.add(p, &format_date(date));
    }
}

fn check_not_reserved(name: &str) {
    if is_tika_native(name) {
        panic!(
            "Writing reserved key '{name}' via the String API is not allowed: use its Property \
             constant (see TikaCoreProperties), #add(KeyPrefix,String,String) for \
             document-derived names, #putAll to copy another Metadata, or #setTrusted for \
             intentional reconstruction; see migration-to-4x/metadata-changes-4x in the docs."
        );
    }
}

impl PartialEq for Metadata {
    /// Same names with the same values in the same order; key order ignored.
    fn eq(&self, other: &Self) -> bool {
        self.data.len() == other.data.len()
            && self
                .data
                .iter()
                .all(|(k, v)| other.data.get(k).is_some_and(|o| o == v))
    }
}
impl Eq for Metadata {}

impl Hash for Metadata {
    /// Order-independent, consistent with `eq`.
    fn hash<H: Hasher>(&self, state: &mut H) {
        let mut sum: u64 = 0;
        for entry in &self.data {
            let mut h = DefaultHasher::new();
            entry.hash(&mut h);
            sum = sum.wrapping_add(h.finish());
        }
        state.write_u64(sum);
    }
}

impl fmt::Display for Metadata {
    /// Java `toString`: `name=value` pairs separated by spaces.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        for (name, values) in &self.data {
            for v in values {
                if !first {
                    f.write_str(" ")?;
                }
                first = false;
                write!(f, "{name}={v}")?;
            }
        }
        Ok(())
    }
}

impl fmt::Debug for Metadata {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.data.iter()).finish()
    }
}
