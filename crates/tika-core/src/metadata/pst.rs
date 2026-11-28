// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.PST`.

use super::Property;

pub const PST_PREFIX: &str = "pst:";

properties! {
    DESCRIPTOR_NODE_ID = Property::internal_text("pst:descriptor-node-id");
    IS_VALID = Property::internal_boolean("pst:is-valid");
}
