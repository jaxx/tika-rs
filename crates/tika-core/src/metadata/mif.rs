// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.MIF`.
//!
//! FrameMaker MIF properties collection.

use super::Property;

pub const MIF_PREFIX: &str = "mif:";

properties! {
    /// Count of MIF `LeftMasterPage`/`RightMasterPage`/`OtherMasterPage`
    /// pages.
    MASTER_PAGE_COUNT = Property::internal_integer("mif:master-page-count");
    /// Count of MIF `ReferencePage` pages.
    REFERENCE_PAGE_COUNT = Property::internal_integer("mif:reference-page-count");
    /// Sum of body, master, and reference page counts.
    TOTAL_PAGE_COUNT = Property::internal_integer("mif:total-page-count");
}
