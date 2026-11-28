// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.serialization.serdes.{MetadataSerializer,
//! MetadataDeserializer}`.

use std::cmp::Ordering;
use std::io;

use tika_core::java::java_compare;
use tika_core::metadata::tika_core_properties::TIKA_CONTENT;
use tika_core::metadata::{Metadata, ValueType};

use crate::json::{Generator, StreamReadConstraints, Value, invalid, parse_one, to_compact};
use crate::metadata_value_types;

/// Java `MetadataSerializer`: one metadata object as a JSON object, each
/// name a string or, when multi-valued, an array of strings. Pretty output
/// sorts the names (UTF-16 order) with `tk:content` last; compact output
/// keeps Java's `names()` order.
///
/// With typed values (`typed_value_constraints` set), values of keys
/// registered as INTEGER, REAL and BOOLEAN are written as JSON numbers and
/// booleans, and a single value of a JSON key as the JSON it holds, when it
/// is well formed and a reader held to those constraints could read it
/// back; otherwise it stays a string.
#[derive(Debug, Clone, Copy, Default)]
pub struct MetadataSerializer {
    pretty_print: bool,
    typed_value_constraints: Option<StreamReadConstraints>,
}

/// The pretty serializer's order: `tk:content` last, else `compareTo`.
fn metadata_key_order(a: &str, b: &str) -> Ordering {
    let content = TIKA_CONTENT.name();
    if a == content {
        return Ordering::Greater;
    }
    if b == content {
        return Ordering::Less;
    }
    java_compare(a, b)
}

impl MetadataSerializer {
    pub fn new(pretty_print: bool, typed_value_constraints: Option<StreamReadConstraints>) -> Self {
        MetadataSerializer {
            pretty_print,
            typed_value_constraints,
        }
    }

    pub(crate) fn serialize(&self, metadata: &Metadata, g: &mut Generator) {
        g.start_object();
        let mut names = metadata.java_names();
        if self.pretty_print {
            names.sort_by(|a, b| metadata_key_order(a, b));
        }
        let mut count = 0;
        for n in names {
            let v = metadata.get_values(n);
            if v.is_empty() {
                continue;
            }
            let type_ = self.value_type(n);
            g.field(count, n);
            count += 1;
            if v.len() == 1 {
                if type_ != Some(ValueType::Json) || !self.write_json(&v[0], g) {
                    self.write_value(type_, &v[0], g);
                }
            } else {
                g.start_array();
                for (i, s) in v.iter().enumerate() {
                    g.element(i);
                    self.write_value(type_, s, g);
                }
                g.end_array(v.len());
            }
        }
        g.end_object(count);
    }

    fn value_type(&self, name: &str) -> Option<ValueType> {
        self.typed_value_constraints?;
        metadata_value_types::get(name)
    }

    fn write_value(&self, type_: Option<ValueType>, value: &str, g: &mut Generator) {
        let literal = match type_ {
            Some(ValueType::Boolean) => value == "true" || value == "false",
            Some(ValueType::Integer) => self.is_number(value, is_json_integer),
            Some(ValueType::Real) => self.is_number(value, is_json_number),
            _ => false,
        };
        if literal {
            g.raw(value);
        } else {
            g.string(value);
        }
    }

    fn is_number(&self, value: &str, pattern: fn(&str) -> bool) -> bool {
        let max = self
            .typed_value_constraints
            .expect("typed")
            .max_number_length;
        value.len() <= max && pattern(value)
    }

    /// Writes the value as JSON if it is one JSON document that the
    /// deserializer reads back as this one value (an object, or an array
    /// holding an object or array).
    fn write_json(&self, value: &str, g: &mut Generator) -> bool {
        let constraints = self.typed_value_constraints.expect("typed");
        let Ok(parsed) = parse_one(value, constraints) else {
            return false;
        };
        if !is_one_value(&parsed) {
            return false;
        }
        g.value(&parsed);
        true
    }
}

/// `-?(?:0|[1-9][0-9]*)`.
fn is_json_integer(s: &str) -> bool {
    let d = s.strip_prefix('-').unwrap_or(s);
    !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit()) && (d == "0" || !d.starts_with('0'))
}

/// `-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?`.
fn is_json_number(s: &str) -> bool {
    let (mantissa, exp) = match s.find(['e', 'E']) {
        Some(i) => (&s[..i], Some(&s[i + 1..])),
        None => (s, None),
    };
    if let Some(e) = exp {
        let e = e.strip_prefix(['+', '-']).unwrap_or(e);
        if e.is_empty() || !e.bytes().all(|c| c.is_ascii_digit()) {
            return false;
        }
    }
    match mantissa.split_once('.') {
        Some((int, frac)) => {
            is_json_integer(int) && !frac.is_empty() && frac.bytes().all(|c| c.is_ascii_digit())
        }
        None => is_json_integer(mantissa),
    }
}

/// `MetadataDeserializer.isOneValue`: an object, or an array holding an
/// object or array.
pub(crate) fn is_one_value(v: &Value) -> bool {
    match v {
        Value::Object(_) => true,
        Value::Array(items) => items
            .iter()
            .any(|i| matches!(i, Value::Array(_) | Value::Object(_))),
        _ => false,
    }
}

/// Java `MetadataDeserializer` over a parsed object: a scalar is one value
/// (a number keeps its text, `null` is the string `null`), an array of
/// scalars is several, and an object, or an array holding an object or
/// array, is one value in compact JSON. Values go through
/// `Metadata::reconstruct`, so reserved names come back too; a repeated
/// name keeps the last scalar.
pub(crate) fn deserialize(value: &Value) -> io::Result<Metadata> {
    let Value::Object(members) = value else {
        return Err(invalid("expected a JSON object"));
    };
    let mut metadata = Metadata::new();
    for (field, v) in members {
        if let Some(text) = v.scalar_text() {
            metadata.reconstruct(field, text, false);
        } else if is_one_value(v) {
            metadata.reconstruct(field, &to_compact(v), false);
        } else if let Value::Array(items) = v {
            for item in items {
                metadata.reconstruct(field, item.scalar_text().expect("scalar"), true);
            }
        }
    }
    Ok(metadata)
}
