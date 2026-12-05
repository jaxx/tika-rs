// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.ParseRecord`.

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::config::{EmbeddedLimits, TimeoutLimits};
use crate::error::TikaError;
use crate::metadata::{Metadata, tika_core_properties};
use crate::parser::ParseContext;

/// Hard limits, so crafted files cannot exhaust memory.
const MAX_PARSERS: usize = 100;
const MAX_EXCEPTIONS: usize = 100;
const MAX_WARNINGS: usize = 100;
const MAX_METADATA_LIST_SIZE: usize = 100;
const MAX_EXTERNAL_REFERENCE_LENGTH: usize = 1000;

#[derive(Debug, Default)]
struct Inner {
    depth: i32,
    parsers: Vec<String>,
    exceptions: Vec<TikaError>,
    warnings: Vec<String>,
    metadata_list: Vec<Metadata>,
    /// The documents being parsed, by identity (the `Metadata` address),
    /// innermost last.
    documents: Vec<usize>,
    /// External references the XML parser met in each open document,
    /// parallel to `documents`, not yet written to its metadata.
    pending_references: Vec<Vec<String>>,
    external_reference_in_embedded: bool,
    write_limit_reached: bool,
    embedded_count: i32,
    embedded_depth: i32,
    max_embedded_depth: i32,
    max_embedded_count: i32,
    throw_on_max_depth: bool,
    throw_on_max_count: bool,
    embedded_depth_limit_reached: bool,
    embedded_count_limit_reached: bool,
    throw_on_deadline: bool,
    task_deadline_reached: bool,
}

/// What happened during one parse, across its embedded documents: the
/// nesting depth, the parsers used, exceptions and warnings swallowed on
/// the way, limits reached. Lives in the `ParseContext`; a `Clone` handle
/// on shared state (Java shares the object).
#[derive(Clone)]
pub struct ParseRecord(Arc<Mutex<Inner>>);

impl fmt::Debug for ParseRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let i = self.lock();
        f.debug_struct("ParseRecord")
            .field("depth", &i.depth)
            .field("parsers", &i.parsers)
            .finish_non_exhaustive()
    }
}

impl Default for ParseRecord {
    fn default() -> Self {
        ParseRecord::new()
    }
}

impl ParseRecord {
    /// `MAX_EXTERNAL_REFERENCES`.
    pub const MAX_EXTERNAL_REFERENCES: i32 = 20;

    /// `new ParseRecord()`: no embedded limits.
    pub fn new() -> Self {
        ParseRecord(Arc::new(Mutex::new(Inner {
            max_embedded_depth: -1,
            max_embedded_count: -1,
            ..Inner::default()
        })))
    }

    /// `newInstance(context)`: limits from the context's
    /// [`EmbeddedLimits`] and [`TimeoutLimits`].
    pub fn new_instance(context: Option<&ParseContext>) -> Self {
        let r = ParseRecord::new();
        let limits = EmbeddedLimits::get(context);
        {
            let mut i = r.lock();
            i.max_embedded_depth = limits.get_max_depth();
            i.max_embedded_count = limits.get_max_count();
            i.throw_on_max_depth = limits.is_throw_on_max_depth();
            i.throw_on_max_count = limits.is_throw_on_max_count();
            i.throw_on_deadline = TimeoutLimits::get(context).is_throw_on_deadline();
        }
        r
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The same record (Java `==`).
    pub fn same(&self, other: &ParseRecord) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// `beforeParse(metadata)`: a document's parse starts.
    pub fn before_parse(&self, metadata: &Metadata) {
        let mut i = self.lock();
        i.depth += 1;
        i.documents.push(metadata as *const Metadata as usize);
        i.pending_references.push(Vec::new());
    }

    /// `afterParse()`: the innermost parse ended.
    pub fn after_parse(&self) {
        let mut i = self.lock();
        i.depth -= 1;
        i.documents.pop();
        i.pending_references.pop();
    }

    /// `addExternalReference(reference)`: record a reference to an
    /// external resource (an XML entity or DTD) in the innermost document's
    /// metadata, which the caller passes in (Java keeps it). Counts every
    /// one; keeps the first 20, each cut to 1000 characters. Outside a
    /// parse, nothing.
    pub fn add_external_reference(&self, reference: &str, metadata: &mut Metadata) {
        let mut i = self.lock();
        if i.documents.is_empty() {
            return;
        }
        let count_key = &*tika_core_properties::XML_EXTERNAL_REFERENCE_COUNT;
        let count = metadata.get_int(count_key).unwrap_or(0);
        metadata.set_int(count_key, count + 1);
        if count < Self::MAX_EXTERNAL_REFERENCES {
            let value = substring_units(reference, MAX_EXTERNAL_REFERENCE_LENGTH);
            metadata.add(&tika_core_properties::XML_EXTERNAL_REFERENCE, value);
        }
        // composite delegation pushes the same metadata again; embedded
        // documents bring their own
        if i.documents.last() != i.documents.first() {
            i.external_reference_in_embedded = true;
        }
    }

    /// `addExternalReference(reference)` as the XML parser's entity
    /// resolver calls it, without the document's metadata at hand: the
    /// reference is queued on the innermost document and written to its
    /// metadata by [`flush_external_references`](Self::flush_external_references)
    /// when its parse ends (Java writes it at once; the metadata ends the
    /// same). A `None` reference, or one outside a parse, is ignored.
    pub fn queue_external_reference(&self, reference: Option<&str>) {
        let mut i = self.lock();
        let Some(reference) = reference else {
            return;
        };
        if i.documents.is_empty() {
            return;
        }
        if i.documents.last() != i.documents.first() {
            i.external_reference_in_embedded = true;
        }
        if let Some(pending) = i.pending_references.last_mut() {
            pending.push(reference.to_string());
        }
    }

    /// Writes the innermost document's queued external references into
    /// its `metadata`, as [`add_external_reference`](Self::add_external_reference).
    pub fn flush_external_references(&self, metadata: &mut Metadata) {
        let pending = match self.lock().pending_references.last_mut() {
            Some(pending) => std::mem::take(pending),
            None => return,
        };
        for reference in pending {
            self.add_external_reference(&reference, metadata);
        }
    }

    pub fn is_external_reference_in_embedded(&self) -> bool {
        self.lock().external_reference_in_embedded
    }

    pub fn get_depth(&self) -> i32 {
        self.lock().depth
    }

    /// `getParsers()`: the parser classes used, in first-use order.
    pub fn get_parsers(&self) -> Vec<String> {
        self.lock().parsers.clone()
    }

    pub fn add_parser_class(&self, parser_class: &str) {
        let mut i = self.lock();
        if i.parsers.len() < MAX_PARSERS && !i.parsers.iter().any(|p| p == parser_class) {
            i.parsers.push(parser_class.to_string());
        }
    }

    pub fn add_exception(&self, e: TikaError) {
        let mut i = self.lock();
        if i.exceptions.len() < MAX_EXCEPTIONS {
            i.exceptions.push(e);
        }
    }

    pub fn add_warning(&self, msg: &str) {
        let mut i = self.lock();
        if i.warnings.len() < MAX_WARNINGS {
            i.warnings.push(msg.to_string());
        }
    }

    pub fn add_metadata(&self, metadata: Metadata) {
        let mut i = self.lock();
        if i.metadata_list.len() < MAX_METADATA_LIST_SIZE {
            i.metadata_list.push(metadata);
        }
    }

    pub fn set_write_limit_reached(&self, v: bool) {
        self.lock().write_limit_reached = v;
    }

    /// `getExceptions()`, read through `f`.
    pub fn with_exceptions<R>(&self, f: impl FnOnce(&[TikaError]) -> R) -> R {
        f(&self.lock().exceptions)
    }

    pub fn get_warnings(&self) -> Vec<String> {
        self.lock().warnings.clone()
    }

    pub fn is_write_limit_reached(&self) -> bool {
        self.lock().write_limit_reached
    }

    /// `getMetadataList()`, read through `f`.
    pub fn with_metadata_list<R>(&self, f: impl FnOnce(&[Metadata]) -> R) -> R {
        f(&self.lock().metadata_list)
    }

    pub fn is_throw_on_max_depth(&self) -> bool {
        self.lock().throw_on_max_depth
    }

    pub fn is_throw_on_max_count(&self) -> bool {
        self.lock().throw_on_max_count
    }

    pub fn set_embedded_depth_limit_reached(&self, v: bool) {
        self.lock().embedded_depth_limit_reached = v;
    }

    pub fn set_embedded_count_limit_reached(&self, v: bool) {
        self.lock().embedded_count_limit_reached = v;
    }

    pub fn increment_embedded_count(&self) {
        self.lock().embedded_count += 1;
    }

    pub fn enter_embedded(&self) {
        self.lock().embedded_depth += 1;
    }

    /// Panics without a matching `enter_embedded` (Java's
    /// `IllegalStateException`).
    pub fn exit_embedded(&self) {
        let mut i = self.lock();
        if i.embedded_depth <= 0 {
            drop(i);
            panic!("exitEmbedded() without a matching enterEmbedded()");
        }
        i.embedded_depth -= 1;
    }

    pub fn get_embedded_depth(&self) -> i32 {
        self.lock().embedded_depth
    }

    pub fn get_embedded_count(&self) -> i32 {
        self.lock().embedded_count
    }

    pub fn set_max_embedded_depth(&self, v: i32) {
        self.lock().max_embedded_depth = v;
    }

    pub fn get_max_embedded_depth(&self) -> i32 {
        self.lock().max_embedded_depth
    }

    pub fn set_max_embedded_count(&self, v: i32) {
        self.lock().max_embedded_count = v;
    }

    pub fn get_max_embedded_count(&self) -> i32 {
        self.lock().max_embedded_count
    }

    pub fn is_embedded_depth_limit_reached(&self) -> bool {
        self.lock().embedded_depth_limit_reached
    }

    pub fn is_embedded_count_limit_reached(&self) -> bool {
        self.lock().embedded_count_limit_reached
    }

    pub fn set_throw_on_deadline(&self, v: bool) {
        self.lock().throw_on_deadline = v;
    }

    pub fn is_throw_on_deadline(&self) -> bool {
        self.lock().throw_on_deadline
    }

    pub fn set_task_deadline_reached(&self, v: bool) {
        self.lock().task_deadline_reached = v;
    }

    pub fn is_task_deadline_reached(&self) -> bool {
        self.lock().task_deadline_reached
    }
}

/// Java `s.substring(0, max)` when longer: the first `max` UTF-16 units
/// (a pair split by the cut is left out whole).
fn substring_units(s: &str, max: usize) -> &str {
    let mut units = 0;
    for (i, c) in s.char_indices() {
        units += c.len_utf16();
        if units > max {
            return &s[..i];
        }
    }
    s
}
