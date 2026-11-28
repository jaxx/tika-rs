// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.utils.CompareUtils`.

use std::cmp::Ordering;

use crate::java::java_compare;

/// `compareClassName(o1, o2)` over the class names: by name (Java
/// `String.compareTo`) when both or neither are Tika's, else the non-Tika
/// one first. A Tika class is a Java `org.apache.tika.` name, or a Rust
/// path in a `tika_*` crate.
pub fn compare_class_name(a: &str, b: &str) -> Ordering {
    let tika = |n: &str| n.starts_with("org.apache.tika.") || n.starts_with("tika_");
    match (tika(a), tika(b)) {
        (x, y) if x == y => java_compare(a, b),
        (true, _) => Ordering::Greater,
        _ => Ordering::Less,
    }
}
