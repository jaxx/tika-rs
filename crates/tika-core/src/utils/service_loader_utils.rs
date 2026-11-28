// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.utils.ServiceLoaderUtils`.
//!
//! `newInstance(Class, ServiceLoader)` is n/a: Rust has no reflection, and
//! the registries build their services themselves.

use crate::utils::compare_utils::compare_class_name;

/// `sortLoadedClasses(loaded)`: non-Tika classes before Tika ones, each
/// group by class name ([`compare_class_name`]). Stable, as Java's
/// `List.sort`.
pub fn sort_loaded_classes<T>(loaded: &mut [T], class_name: impl Fn(&T) -> &str) {
    loaded.sort_by(|a, b| compare_class_name(class_name(a), class_name(b)));
}
