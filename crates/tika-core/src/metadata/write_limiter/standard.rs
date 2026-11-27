// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.writelimiter.StandardMetadataLimiter`
//! and `StandardMetadataLimiterFactory`.
//!
//! Limits what a parser can add by total estimated size, per-field size,
//! values per field and key size, and filters fields by include/exclude
//! lists. Sizes are UTF-16 bytes (`2 * String.length()`), a rough estimate of
//! Java's in-memory cost, kept so limits mean the same as in Tika configs.
//!
//! Fields in [`ALWAYS_SET_FIELDS`] / [`ALWAYS_ADD_FIELDS`] bypass the total
//! budget; except `tk:content` they are truncated at
//! `max(300, max_field_size)` bytes (never truncate a MIME type) and count
//! towards the total.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::LazyLock;

use super::{MetadataData, MetadataWriteLimiter, MetadataWriteLimiterFactory};
use crate::java::{java_is_blank, java_len};
use crate::metadata::{access_permissions, http_headers, tika_core_properties as tcp};

/// Fields always set, whatever the budget.
pub static ALWAYS_SET_FIELDS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    HashSet::from([
        http_headers::CONTENT_LENGTH.name(),
        http_headers::CONTENT_TYPE.name(),
        http_headers::CONTENT_ENCODING.name(),
        tcp::CONTENT_TYPE_USER_OVERRIDE.name(),
        tcp::CONTENT_TYPE_PARSER_OVERRIDE.name(),
        tcp::CONTENT_TYPE_HINT.name(),
        tcp::TIKA_CONTENT.name(),
        tcp::RESOURCE_NAME_KEY.name(),
        access_permissions::EXTRACT_CONTENT.name(),
        access_permissions::EXTRACT_FOR_ACCESSIBILITY.name(),
        http_headers::CONTENT_DISPOSITION.name(),
        tcp::CONTAINER_EXCEPTION.name(),
    ])
});

/// Fields always added, whatever the budget (bag-typed: one embedded-file
/// failure per add must not clobber prior ones).
pub static ALWAYS_ADD_FIELDS: LazyLock<HashSet<&'static str>> =
    LazyLock::new(|| HashSet::from([tcp::TIKA_PARSED_BY.name(), tcp::EMBEDDED_EXCEPTION.name()]));

/// Allow at least this many bytes in the "always" fields. As of 2022-03 the
/// longest MIME type is 146 chars; doubling gives some leeway.
const MINIMUM_MAX_FIELD_SIZE_IN_ALWAYS_FIELDS: i64 = 300;

/// Java `2 * s.length()`.
fn estimate_size(s: &str) -> i64 {
    2 * java_len(s) as i64
}

fn set_truncated(data: &mut MetadataData) {
    data.insert(
        tcp::TRUNCATED_METADATA.name().to_string(),
        vec!["true".into()],
    );
}

/// Keep the first `length` UTF-16BE bytes; a trailing half char or lone high
/// surrogate is dropped (Java decodes with `CodingErrorAction.IGNORE`). Marks
/// the metadata truncated.
fn truncate(value: &str, length: i64, data: &mut MetadataData) -> String {
    set_truncated(data);
    let units: Vec<u16> = value.encode_utf16().collect();
    if length < 0 || length as usize > units.len() * 2 {
        // Java: ByteBuffer.wrap(bytes, 0, length) throws IndexOutOfBoundsException
        // (reachable with a negative maxKeySize).
        panic!(
            "Range [0, 0 + {length}) out of bounds for length {}",
            units.len() * 2
        );
    }
    let mut keep = &units[..length as usize / 2];
    if let Some(&last) = keep.last()
        && (0xD800..=0xDBFF).contains(&last)
    {
        keep = &keep[..keep.len() - 1];
    }
    String::from_utf16(keep).expect("prefix of valid UTF-16 minus a dangling high surrogate")
}

/// Java `StringSizePair` (the `truncated` flag is never read).
struct FilterKey {
    string: String,
    size: i64,
}

/// See the module docs. Not thread safe in Java either; one per `Metadata`.
///
/// Arithmetic is `i64` where Java uses `int` (no wrap-around past 2 GiB).
#[derive(Debug, Clone)]
pub struct StandardMetadataLimiter {
    include_empty: bool,
    max_total_estimated_size: i64,
    max_values_per_field: i64,
    max_field_size: i64,
    max_key_size: i64,
    include_fields: HashSet<String>,
    exclude_fields: HashSet<String>,
    field_sizes: HashMap<String, i64>,
    /// Estimated size in UTF-16 bytes; can exceed the max.
    estimated_size: i64,
}

impl StandardMetadataLimiter {
    /// `max_key_size`: keys are truncated to this many bytes (Java documents
    /// "< 0: no truncation", but a negative value throws on the first key;
    /// ported as a panic). Empty `include_fields` means all fields.
    /// (Protected in Java; normally built by the factory.)
    pub fn new(
        max_key_size: i32,
        max_field_size: i32,
        max_estimated_size: i32,
        max_values_per_field: i32,
        include_fields: HashSet<String>,
        exclude_fields: HashSet<String>,
        include_empty: bool,
    ) -> Self {
        StandardMetadataLimiter {
            include_empty,
            max_total_estimated_size: max_estimated_size.into(),
            max_values_per_field: max_values_per_field.into(),
            max_field_size: max_field_size.into(),
            max_key_size: max_key_size.into(),
            include_fields,
            exclude_fields,
            field_sizes: HashMap::new(),
            estimated_size: 0,
        }
    }

    fn always_max_field_length(&self) -> i64 {
        MINIMUM_MAX_FIELD_SIZE_IN_ALWAYS_FIELDS.max(self.max_field_size)
    }

    fn set_always_include(&mut self, field: &str, value: &str, data: &mut MetadataData) {
        if field == tcp::TIKA_CONTENT.name() {
            data.insert(field.to_string(), vec![value.to_string()]);
            return;
        }
        let mut size_to_add = estimate_size(value);
        let max = self.always_max_field_length();
        let mut to_set = value.to_string();
        if size_to_add > max {
            to_set = truncate(value, max, data);
            size_to_add = estimate_size(&to_set);
        }
        let mut total_added = if data.contains_key(field) {
            0
        } else {
            estimate_size(field)
        };
        total_added += size_to_add;
        // this should only ever be single valued
        if let Some(first) = data.get(field).and_then(|v| v.first()) {
            total_added -= estimate_size(first);
        }
        self.estimated_size += total_added;
        data.insert(field.to_string(), vec![to_set]);
    }

    fn add_always_include(&mut self, field: &str, value: &str, data: &mut MetadataData) {
        if field == tcp::TIKA_CONTENT.name() {
            data.insert(field.to_string(), vec![value.to_string()]);
            return;
        }
        let Some(existing) = data.get(field) else {
            self.set_always_include(field, value, data);
            return;
        };
        if existing.len() as i64 >= self.max_values_per_field {
            set_truncated(data);
            return;
        }
        let mut to_add_size = estimate_size(value);
        let max = self.always_max_field_length();
        let mut to_add = value.to_string();
        if to_add_size > max {
            to_add = truncate(value, max, data);
            to_add_size = estimate_size(&to_add);
        }
        // the key is present here, so Java adds no key size
        self.estimated_size += to_add_size;
        data.get_mut(field).expect("checked above").push(to_add);
    }

    /// Max value size allowed when setting.
    fn max_allowed_to_set(&self, key: &FilterKey) -> i64 {
        let existing = self.field_sizes.get(&key.string).copied();
        let mut allowed_by_max_total = self.max_total_estimated_size - self.estimated_size;
        // an overwritten value's size becomes available
        allowed_by_max_total += existing.unwrap_or(0);
        // a new key costs its own size
        if existing.is_none() {
            allowed_by_max_total -= key.size;
        }
        self.max_field_size.min(allowed_by_max_total)
    }

    /// Max value size allowed when adding.
    fn max_allowed_to_add(&self, key: &FilterKey) -> i64 {
        let existing = self.field_sizes.get(&key.string).copied();
        let allowed_by_max_field = self.max_field_size - existing.unwrap_or(0);
        let mut allowed_by_max_total = self.max_total_estimated_size - self.estimated_size - 1;
        if existing.is_none() {
            allowed_by_max_total -= key.size;
        }
        allowed_by_max_field.min(allowed_by_max_total)
    }

    fn set_filter_key(&mut self, key: &FilterKey, value: &str, data: &mut MetadataData) {
        // if you can't even add the key, give up now
        if !data.contains_key(&key.string)
            && key.size + self.estimated_size > self.max_total_estimated_size
        {
            set_truncated(data);
            return;
        }
        let field_size_opt = self.field_sizes.get(&key.string).copied();
        let field_size = field_size_opt.unwrap_or(0);
        let max_allowed = self.max_allowed_to_set(key);
        if max_allowed <= 0 {
            set_truncated(data);
            return;
        }
        let mut value_length = estimate_size(value);
        let mut to_set = value.to_string();
        if value_length > max_allowed {
            to_set = truncate(value, max_allowed, data);
            value_length = estimate_size(&to_set);
            if value_length == 0 {
                return;
            }
        }
        let mut added_overall = 0;
        if field_size_opt.is_none() {
            // new key: count it; an overwrite does not
            added_overall += key.size;
        }
        added_overall += value_length - field_size;
        self.estimated_size += added_overall;
        self.field_sizes.insert(key.string.clone(), value_length);
        data.insert(key.string.clone(), vec![to_set]);
    }

    fn filter_key(&self, field: &str, data: &mut MetadataData) -> FilterKey {
        let size = estimate_size(field);
        if size <= self.max_key_size {
            return FilterKey {
                string: field.to_string(),
                size,
            };
        }
        let to_write = truncate(field, self.max_key_size, data);
        FilterKey {
            size: estimate_size(&to_write),
            string: to_write,
        }
    }

    fn include(&self, field: &str, value: Option<&str>) -> bool {
        self.include_field(field) && self.include_value(value)
    }

    /// Null/blank check (not length).
    fn include_value(&self, value: Option<&str>) -> bool {
        self.include_empty || value.is_some_and(|v| !java_is_blank(v))
    }

    fn include_field(&self, name: &str) -> bool {
        // the always fields must pass
        if ALWAYS_SET_FIELDS.contains(name) || ALWAYS_ADD_FIELDS.contains(name) {
            return true;
        }
        if self.exclude_fields.contains(name) {
            return false;
        }
        self.include_fields.is_empty() || self.include_fields.contains(name)
    }
}

impl MetadataWriteLimiter for StandardMetadataLimiter {
    fn set(&mut self, field: &str, value: Option<&str>, data: &mut MetadataData) {
        // legacy behaviour: setting null removes the key (sizes not refunded)
        let Some(value) = value else {
            data.shift_remove(field);
            return;
        };
        if !self.include(field, Some(value)) {
            return;
        }
        if ALWAYS_SET_FIELDS.contains(field) || ALWAYS_ADD_FIELDS.contains(field) {
            self.set_always_include(field, value, data);
            return;
        }
        let key = self.filter_key(field, data);
        self.set_filter_key(&key, value, data);
    }

    fn add(&mut self, field: &str, value: Option<&str>, data: &mut MetadataData) {
        if !self.include(field, value) {
            return;
        }
        // Java would store a null array element on some paths; a Rust
        // Vec<String> cannot hold one, so a null add is a no-op.
        let Some(value) = value else {
            return;
        };
        if ALWAYS_SET_FIELDS.contains(field) {
            self.set_always_include(field, value, data);
            return;
        } else if ALWAYS_ADD_FIELDS.contains(field) {
            self.add_always_include(field, value, data);
            return;
        }
        let key = self.filter_key(field, data);
        let Some(vals) = data.get(&key.string) else {
            self.set_filter_key(&key, value, data);
            return;
        };
        if vals.len() as i64 >= self.max_values_per_field {
            set_truncated(data);
            return;
        }
        let field_size_opt = self.field_sizes.get(&key.string).copied();
        let field_size = field_size_opt.unwrap_or(0);
        let max_allowed = self.max_allowed_to_add(&key);
        // == 1 would allow one byte of two, i.e. "", so <=
        if max_allowed <= 1 {
            set_truncated(data);
            return;
        }
        let mut value_length = estimate_size(value);
        let mut to_add = value.to_string();
        if value_length > max_allowed {
            to_add = truncate(value, max_allowed, data);
            value_length = estimate_size(&to_add);
            if value_length == 0 {
                return;
            }
        }
        let mut added_overall = value_length;
        if field_size_opt.is_none() {
            added_overall += key.size;
        }
        self.estimated_size += added_overall;
        self.field_sizes
            .insert(key.string.clone(), value_length + field_size);
        data.get_mut(&key.string)
            .expect("checked above")
            .push(to_add);
    }

    fn box_clone(&self) -> Box<dyn MetadataWriteLimiter> {
        Box::new(self.clone())
    }
}

/// Builds [`StandardMetadataLimiter`]s from configured limits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StandardMetadataLimiterFactory {
    include_fields: HashSet<String>,
    exclude_fields: HashSet<String>,
    max_key_size: i32,
    max_field_size: i32,
    max_total_bytes: i32,
    max_values_per_field: i32,
    include_empty: bool,
}

impl Default for StandardMetadataLimiterFactory {
    fn default() -> Self {
        StandardMetadataLimiterFactory {
            include_fields: HashSet::new(),
            exclude_fields: HashSet::new(),
            max_key_size: Self::DEFAULT_MAX_KEY_SIZE,
            max_field_size: Self::DEFAULT_MAX_FIELD_SIZE,
            max_total_bytes: Self::DEFAULT_MAX_TOTAL_BYTES,
            max_values_per_field: Self::DEFAULT_MAX_VALUES_PER_FIELD,
            include_empty: false,
        }
    }
}

impl StandardMetadataLimiterFactory {
    pub const DEFAULT_MAX_KEY_SIZE: i32 = 1024;
    pub const DEFAULT_MAX_FIELD_SIZE: i32 = 100 * 1024;
    pub const DEFAULT_MAX_TOTAL_BYTES: i32 = 10 * 1024 * 1024;
    pub const DEFAULT_MAX_VALUES_PER_FIELD: i32 = 10;

    pub fn new() -> Self {
        Self::default()
    }

    /// A fresh limiter. Panics (Java `IllegalArgumentException`) on a
    /// negative field or total size, or fewer than one value per field.
    pub fn new_limiter(&self) -> StandardMetadataLimiter {
        if self.max_field_size < 0 {
            panic!("maxFieldSize must be > 0");
        }
        if self.max_values_per_field < 1 {
            panic!("maxValuesPerField must be > 0");
        }
        if self.max_total_bytes < 0 {
            panic!("maxTotalBytes must be > 0");
        }
        StandardMetadataLimiter::new(
            self.max_key_size,
            self.max_field_size,
            self.max_total_bytes,
            self.max_values_per_field,
            self.include_fields.clone(),
            self.exclude_fields.clone(),
            self.include_empty,
        )
    }

    /// Unchanged if no size limit is looser than `ceiling`'s, otherwise each
    /// looser limit reduced to the ceiling's; field selection stays the
    /// request's. (Java returns `this` in the first case; here a clone.)
    pub fn tightened_to(&self, ceiling: &StandardMetadataLimiterFactory) -> Self {
        StandardMetadataLimiterFactory {
            include_fields: self.include_fields.clone(),
            exclude_fields: self.exclude_fields.clone(),
            include_empty: self.include_empty,
            max_key_size: self.max_key_size.min(ceiling.max_key_size),
            max_field_size: self.max_field_size.min(ceiling.max_field_size),
            max_total_bytes: self.max_total_bytes.min(ceiling.max_total_bytes),
            max_values_per_field: self.max_values_per_field.min(ceiling.max_values_per_field),
        }
    }

    pub fn set_include_fields(&mut self, fields: HashSet<String>) {
        self.include_fields = fields;
    }
    pub fn set_exclude_fields(&mut self, fields: HashSet<String>) {
        self.exclude_fields = fields;
    }
    pub fn set_max_total_bytes(&mut self, v: i32) {
        self.max_total_bytes = v;
    }
    pub fn set_max_key_size(&mut self, v: i32) {
        self.max_key_size = v;
    }
    pub fn set_max_field_size(&mut self, v: i32) {
        self.max_field_size = v;
    }
    pub fn set_include_empty(&mut self, v: bool) {
        self.include_empty = v;
    }
    pub fn set_max_values_per_field(&mut self, v: i32) {
        self.max_values_per_field = v;
    }

    pub fn include_fields(&self) -> &HashSet<String> {
        &self.include_fields
    }
    pub fn exclude_fields(&self) -> &HashSet<String> {
        &self.exclude_fields
    }
    pub fn max_key_size(&self) -> i32 {
        self.max_key_size
    }
    pub fn max_field_size(&self) -> i32 {
        self.max_field_size
    }
    pub fn max_total_bytes(&self) -> i32 {
        self.max_total_bytes
    }
    pub fn max_values_per_field(&self) -> i32 {
        self.max_values_per_field
    }
    pub fn is_include_empty(&self) -> bool {
        self.include_empty
    }
}

impl MetadataWriteLimiterFactory for StandardMetadataLimiterFactory {
    fn new_instance(&self) -> Box<dyn MetadataWriteLimiter> {
        Box::new(self.new_limiter())
    }
}

/// Java `toString`. Java prints the field sets in `HashSet` order; we sort.
impl fmt::Display for StandardMetadataLimiterFactory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fn set(s: &HashSet<String>) -> String {
            let mut v: Vec<&str> = s.iter().map(String::as_str).collect();
            v.sort_unstable();
            format!("[{}]", v.join(", "))
        }
        write!(
            f,
            "StandardMetadataLimiterFactory{{maxKeySize={}, maxFieldSize={}, maxTotalBytes={}, \
             maxValuesPerField={}, includeFields={}, excludeFields={}, includeEmpty={}}}",
            self.max_key_size,
            self.max_field_size,
            self.max_total_bytes,
            self.max_values_per_field,
            set(&self.include_fields),
            set(&self.exclude_fields),
            self.include_empty
        )
    }
}
