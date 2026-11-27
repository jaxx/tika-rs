// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.mime.Magic`.

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};

use crate::mime::{Clause, MediaType};

/// One `<magic>` clause of a type, with its priority. Java holds the
/// owning `MimeType`; this holds its media type (a `MimeType` is equal,
/// ordered and hashed by its media type, so nothing observable changes),
/// and `MimeTypes` looks the `MimeType` up.
#[derive(Debug, Clone)]
pub struct Magic {
    type_: MediaType,
    priority: i32,
    clause: Clause,
    string: String,
}

impl Magic {
    pub fn new(type_: MediaType, priority: i32, clause: Clause) -> Self {
        let string = format!("[{priority}/{clause}]");
        Magic {
            type_,
            priority,
            clause,
            string,
        }
    }

    /// `getType()`: the owning type's media type.
    pub fn get_type(&self) -> &MediaType {
        &self.type_
    }

    pub fn get_priority(&self) -> i32 {
        self.priority
    }

    pub fn eval(&self, data: &[u8]) -> bool {
        self.clause.eval(data)
    }

    pub fn size(&self) -> usize {
        self.clause.size()
    }
}

impl fmt::Display for Magic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.string)
    }
}

/// `equals`: same type and same string.
impl PartialEq for Magic {
    fn eq(&self, other: &Self) -> bool {
        self.type_ == other.type_ && self.string == other.string
    }
}

impl Eq for Magic {}

impl Hash for Magic {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.type_.hash(state);
        self.string.hash(state);
    }
}

impl PartialOrd for Magic {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// `compareTo`: higher priority first, then longer, then type and string
/// in descending order. Java subtracts `int`s; no realistic priority or
/// size overflows, so plain comparisons are equal to it.
impl Ord for Magic {
    fn cmp(&self, o: &Self) -> Ordering {
        o.priority
            .cmp(&self.priority)
            .then_with(|| o.size().cmp(&self.size()))
            .then_with(|| o.type_.cmp(&self.type_))
            .then_with(|| crate::java::java_compare(&o.string, &self.string))
    }
}
