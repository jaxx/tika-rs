// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.writelimiter.MetadataWriteLimiter` and
//! `Metadata.AcceptAllLimiter`, and `org.apache.tika.metadata.writelimiter`.

mod standard;

pub use standard::{
    ALWAYS_ADD_FIELDS, ALWAYS_SET_FIELDS, StandardMetadataLimiter, StandardMetadataLimiterFactory,
};

use std::fmt;

use indexmap::IndexMap;

/// The raw store behind `Metadata`: name → values, in insertion order.
pub type MetadataData = IndexMap<String, Vec<String>>;

/// Gatekeeper for every write into a `Metadata`. `value == None` is Java's
/// `null` (for `set`: remove the field).
pub trait MetadataWriteLimiter: fmt::Debug + Send + Sync {
    fn add(&mut self, field: &str, value: Option<&str>, data: &mut MetadataData);
    fn set(&mut self, field: &str, value: Option<&str>, data: &mut MetadataData);
    /// Clone into a box (so `Metadata` can be `Clone`).
    fn box_clone(&self) -> Box<dyn MetadataWriteLimiter>;
}

/// The default limiter: accepts everything.
#[derive(Debug, Clone, Copy, Default)]
pub struct AcceptAllLimiter;

impl MetadataWriteLimiter for AcceptAllLimiter {
    fn add(&mut self, field: &str, value: Option<&str>, data: &mut MetadataData) {
        match data.get_mut(field) {
            None => self.set(field, value, data),
            Some(values) => {
                if let Some(v) = value {
                    values.push(v.to_string());
                }
            }
        }
    }

    fn set(&mut self, field: &str, value: Option<&str>, data: &mut MetadataData) {
        match value {
            Some(v) => {
                data.insert(field.to_string(), vec![v.to_string()]);
            }
            None => {
                data.shift_remove(field);
            }
        }
    }

    fn box_clone(&self) -> Box<dyn MetadataWriteLimiter> {
        Box::new(*self)
    }
}

/// Port of `MetadataWriteLimiterFactory`: makes a fresh limiter per
/// `Metadata` (limiters are stateful). Java puts one in the `ParseContext`.
pub trait MetadataWriteLimiterFactory: fmt::Debug + Send + Sync {
    fn new_instance(&self) -> Box<dyn MetadataWriteLimiter>;
}
