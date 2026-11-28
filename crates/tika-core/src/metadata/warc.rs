// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.WARC`.

use super::Property;

pub const PREFIX: &str = "warc:";

properties! {
    WARC_WARNING = Property::external_text_bag("warc:warning");
    WARC_RECORD_CONTENT_TYPE = Property::external_text("warc:record-content-type");
    WARC_PAYLOAD_CONTENT_TYPE = Property::external_text("warc:payload-content-type");
    WARC_RECORD_ID = Property::external_text("warc:WARC-Record-ID");
}
