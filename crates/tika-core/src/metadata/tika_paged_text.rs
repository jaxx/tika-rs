// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.TikaPagedText`: per-page metadata.

use super::Property;

/// `TIKA_PAGED_TEXT_PREFIX`.
pub const TIKA_PAGED_TEXT_PREFIX: &str = "tk:page:";

/// `UNLINKED_PAGE`: the sole value of [`PAGE_NUMBERS`] for a resource in a
/// paginated container that no page references.
pub const UNLINKED_PAGE: i32 = -1;

properties! {
    /// 1-based number of the one page a resource is anchored to.
    PAGE_NUMBER = Property::reserved_internal_integer("tk:page:number");
    /// 1-based numbers of the pages an embedded resource is anchored to.
    PAGE_NUMBERS = Property::reserved_internal_integer_sequence("tk:page:numbers");
    PAGE_ROTATION = Property::reserved_internal_rational("tk:page:rotation");
}
