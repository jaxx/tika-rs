// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.PageAnchoring`: tags an embedded
//! resource's metadata with the pages or sheets of its parent document on
//! which it appears, so every paginated or sheeted parser encodes the
//! convention the same way.
//!
//! - `None`: the anchoring is unknown; both properties are left alone.
//! - empty: known to be in the container but on no page or sheet; the
//!   sequence property is the sentinel alone
//!   ([`tika_paged_text::UNLINKED_PAGE`], [`office::UNLINKED_SHEET`]).
//! - one index: both the single- and the sequence-valued property are set.
//! - several: only the sequence property; the single one is cleared.

use super::{Metadata, Property, office, tika_paged_text};

/// Applies [`tika_paged_text::PAGE_NUMBER`] / [`tika_paged_text::PAGE_NUMBERS`]
/// per the convention. `pages` are 1-based; empty is "known unlinked",
/// `None` is unknown.
pub fn apply_page_metadata(target: Option<&mut Metadata>, pages: Option<&[i32]>) {
    apply_anchor_metadata(
        target,
        pages,
        &tika_paged_text::PAGE_NUMBER,
        &tika_paged_text::PAGE_NUMBERS,
        tika_paged_text::UNLINKED_PAGE,
    );
}

/// Applies [`office::SHEET_NUMBER`] / [`office::SHEET_NUMBERS`] per the
/// same convention as [`apply_page_metadata`].
pub fn apply_sheet_metadata(target: Option<&mut Metadata>, sheets: Option<&[i32]>) {
    apply_anchor_metadata(
        target,
        sheets,
        &office::SHEET_NUMBER,
        &office::SHEET_NUMBERS,
        office::UNLINKED_SHEET,
    );
}

/// The shared core: a no-op for a `None` target or `None` indices. The
/// indices are sorted, not deduplicated (Java's stream `sorted()`); a
/// single index equal to the sentinel sets only the sequence.
pub fn apply_anchor_metadata(
    target: Option<&mut Metadata>,
    indices: Option<&[i32]>,
    single_property: &Property,
    sequence_property: &Property,
    unlinked_sentinel: i32,
) {
    let (Some(target), Some(indices)) = (target, indices) else {
        return;
    };
    // Java filters null elements, which an `&[i32]` cannot hold
    let arr: Vec<i32> = if indices.is_empty() {
        vec![unlinked_sentinel]
    } else {
        let mut arr = indices.to_vec();
        arr.sort_unstable();
        arr
    };
    // clear first: guards against double application
    target.remove(sequence_property.name());
    target.remove(single_property.name());
    for &v in &arr {
        target.add_int(sequence_property, v);
    }
    if arr.len() == 1 && arr[0] != unlinked_sentinel {
        target.set_int(single_property, arr[0]);
    }
}
