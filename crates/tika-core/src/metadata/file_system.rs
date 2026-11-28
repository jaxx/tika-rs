// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.FileSystem`.
//!
//! A collection of metadata elements for file system level metadata

use super::Property;

pub const PREFIX: &str = "fs:";

properties! {
    CREATED = Property::external_date("fs:created");
    MODIFIED = Property::external_date("fs:modified");
    ACCESSED = Property::external_date("fs:accessed");
}
