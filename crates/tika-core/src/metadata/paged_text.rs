// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.PagedText`.
//!
//! XMP Paged-text schema. This is a collection of property definition
//! constants for the paged text properties defined in the XMP standard.

use super::Property;

properties! {
    /// "The number of pages in the document (including any in contained
    /// documents)."
    N_PAGES = Property::internal_integer("xmpTPg:NPages");
}
