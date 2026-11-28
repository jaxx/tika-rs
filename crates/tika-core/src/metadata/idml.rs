// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.IDML`.
//!
//! Adobe InDesign IDML properties collection.

use super::Property;

pub const IDML_PREFIX: &str = "idml:";

properties! {
    /// Total page count summed across all body Spreads.
    SPREAD_PAGE_COUNT = Property::internal_integer("idml:spread-page-count");
    /// Total page count summed across all MasterSpreads.
    MASTER_SPREAD_PAGE_COUNT = Property::internal_integer("idml:master-spread-page-count");
}
