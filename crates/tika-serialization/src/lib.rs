// SPDX-License-Identifier: Apache-2.0

//! Port of Java's `tika-serialization` module: JSON for metadata and
//! metadata lists (`JsonMetadata`, `JsonMetadataList`), written byte for
//! byte as Jackson writes it, and read back.
//!
//! Java keeps the options (pretty printing, typed values, read limits) in
//! static fields set by `TikaLoader` or the CLI. Here they are the fields
//! of a [`JsonMetadata`] or [`JsonMetadataList`] value whose `Default` is
//! Java's initial state.

use std::cmp::Ordering;
use std::io::{self, Read, Write};

use tika_core::java::java_compare;
use tika_core::metadata::Metadata;
use tika_core::metadata::tika_core_properties::TIKA_CONTENT;

mod json;
pub mod metadata_value_types;
pub mod serdes;

pub use json::StreamReadConstraints;
use json::{Generator, Reader, invalid};
pub use serdes::MetadataSerializer;

fn read_all(mut reader: impl Read) -> io::Result<String> {
    let mut text = String::new();
    reader.read_to_string(&mut text)?;
    Ok(text)
}

/// The constraints a value nested `levels` deep must meet to be read back.
fn nested(c: StreamReadConstraints, levels: usize) -> StreamReadConstraints {
    StreamReadConstraints {
        max_nesting_depth: c.max_nesting_depth.saturating_sub(levels),
        ..c
    }
}

/// Java `JsonMetadata`: one metadata object as JSON.
#[derive(Debug, Clone, Copy)]
pub struct JsonMetadata {
    /// `setPrettyPrinting`.
    pub pretty_print: bool,
    /// `setTypedValues`: write values of registered INTEGER, REAL and
    /// BOOLEAN keys as JSON numbers and booleans, and of JSON keys
    /// (`tk:chunks`) as JSON. Reading accepts either form.
    pub typed_values: bool,
    /// `setStreamReadConstraints`.
    pub constraints: StreamReadConstraints,
}

impl Default for JsonMetadata {
    fn default() -> Self {
        JsonMetadata {
            pretty_print: false,
            typed_values: false,
            constraints: StreamReadConstraints {
                max_nesting_depth: 10,
                max_string_length: 20_000_000,
                max_number_length: 500,
            },
        }
    }
}

impl JsonMetadata {
    pub fn new() -> Self {
        Self::default()
    }

    fn serializer(&self) -> MetadataSerializer {
        MetadataSerializer::new(
            self.pretty_print,
            self.typed_values.then(|| nested(self.constraints, 1)),
        )
    }

    /// `toJson(metadata, writer)`: `None` (Java's `null`) writes `null`.
    /// Does not flush.
    pub fn to_json(&self, metadata: Option<&Metadata>, writer: &mut dyn Write) -> io::Result<()> {
        writer.write_all(self.to_json_string(metadata).as_bytes())
    }

    pub fn to_json_string(&self, metadata: Option<&Metadata>) -> String {
        let mut g = Generator::new(self.pretty_print);
        match metadata {
            Some(m) => self.serializer().serialize(m, &mut g),
            None => g.null(),
        }
        g.out
    }

    /// `fromJson(reader)`: `None` for a JSON `null`. Reading stops at the
    /// end of the object; what follows is ignored, as Jackson does. A
    /// top-level value that is neither an object nor `null` reads as empty
    /// metadata (Jackson's deserializer finds no field name).
    pub fn from_json(&self, reader: impl Read) -> io::Result<Option<Metadata>> {
        self.from_json_str(&read_all(reader)?)
    }

    pub fn from_json_str(&self, json: &str) -> io::Result<Option<Metadata>> {
        let mut r = Reader::new(json, self.constraints);
        match r.peek() {
            None => Err(invalid("No content to map due to end-of-input")),
            Some(b'{') => serdes::deserialize(&r.value()?).map(Some),
            Some(b'n') => {
                r.value()?;
                Ok(None)
            }
            Some(_) => Ok(Some(Metadata::new())),
        }
    }
}

/// Java `JsonMetadataList`: a metadata list (a recursive parse) as a JSON
/// array.
#[derive(Debug, Clone, Copy)]
pub struct JsonMetadataList {
    /// `setPrettyPrinting`: the default of [`to_json`](Self::to_json).
    pub pretty_print: bool,
    /// `setTypedValues`, as [`JsonMetadata::typed_values`].
    pub typed_values: bool,
    pub constraints: StreamReadConstraints,
}

impl Default for JsonMetadataList {
    fn default() -> Self {
        JsonMetadataList {
            pretty_print: false,
            typed_values: false,
            constraints: StreamReadConstraints {
                max_nesting_depth: 10,
                max_string_length: 200_000_000,
                max_number_length: 500,
            },
        }
    }
}

impl JsonMetadataList {
    pub fn new() -> Self {
        Self::default()
    }

    /// `toJson(list, writer)`: pretty as [`pretty_print`](Self::pretty_print).
    pub fn to_json(&self, list: Option<&[Metadata]>, writer: &mut dyn Write) -> io::Result<()> {
        self.to_json_pretty(list, writer, self.pretty_print)
    }

    /// `toJson(list, writer, prettyPrint)`.
    pub fn to_json_pretty(
        &self,
        list: Option<&[Metadata]>,
        writer: &mut dyn Write,
        pretty_print: bool,
    ) -> io::Result<()> {
        writer.write_all(self.to_json_string(list, pretty_print).as_bytes())
    }

    pub fn to_json_string(&self, list: Option<&[Metadata]>, pretty_print: bool) -> String {
        let serializer = MetadataSerializer::new(
            pretty_print,
            self.typed_values.then(|| nested(self.constraints, 2)),
        );
        let mut g = Generator::new(pretty_print);
        match list {
            None => g.null(),
            Some(list) => {
                g.start_array();
                for (i, m) in list.iter().enumerate() {
                    g.element(i);
                    serializer.serialize(m, &mut g);
                }
                g.end_array(list.len());
            }
        }
        g.out
    }

    /// `fromJson(reader)`: `None` for a JSON `null`; what follows the array
    /// is ignored. A `null` element (Java: a `null` in the list) and an
    /// element that is not an object (Java loops until out of memory) are
    /// errors.
    pub fn from_json(&self, reader: impl Read) -> io::Result<Option<Vec<Metadata>>> {
        self.from_json_str(&read_all(reader)?)
    }

    pub fn from_json_str(&self, json: &str) -> io::Result<Option<Vec<Metadata>>> {
        let mut r = Reader::new(json, self.constraints);
        match r.peek() {
            None => Err(invalid("No content to map due to end-of-input")),
            Some(b'n') => {
                r.value()?;
                Ok(None)
            }
            Some(b'[') => match r.value()? {
                json::Value::Array(items) => items
                    .iter()
                    .map(serdes::deserialize)
                    .collect::<io::Result<Vec<_>>>()
                    .map(Some),
                _ => unreachable!("an array"),
            },
            Some(_) => Err(invalid(
                "Cannot deserialize value of type `java.util.ArrayList<Metadata>` from a \
                 non-array value",
            )),
        }
    }
}

/// Java `PrettyMetadataKeyComparator`: `None` (Java `null`) last, then
/// `tk:content` last, else `compareTo` (UTF-16 order).
pub fn pretty_metadata_key_compare(a: Option<&str>, b: Option<&str>) -> Ordering {
    let (Some(a), Some(b)) = (a, b) else {
        return if a.is_none() {
            Ordering::Greater
        } else {
            Ordering::Less
        };
    };
    let content = TIKA_CONTENT.name();
    match (a == content, b == content) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => java_compare(a, b),
    }
}
