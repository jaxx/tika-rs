// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.Database`.

use super::Property;

pub const PREFIX: &str = "database:";

properties! {
    TABLE_NAME = Property::external_text_bag("database:table-name");
    ROW_COUNT = Property::external_integer("database:row-count");
    COLUMN_COUNT = Property::external_integer("database:column-count");
    COLUMN_NAME = Property::external_text_bag("database:column-name");
}
