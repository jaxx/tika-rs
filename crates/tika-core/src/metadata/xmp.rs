// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.XMP`.

use super::Property;

pub const NAMESPACE_URI: &str = "http://ns.adobe.com/xap/1.0/";
pub const PREFIX: &str = "xmp";
pub const PREFIX_: &str = "xmp:";

properties! {
    ABOUT = Property::external_text_bag("xmp:About");
    ADVISORY = Property::external_text_bag("xmp:Advisory");
    CREATE_DATE = Property::external_date("xmp:CreateDate");
    CREATOR_TOOL = Property::external_text("xmp:CreatorTool");
    IDENTIFIER = Property::external_text_bag("xmp:Identifier");
    LABEL = Property::external_text("xmp:Label");
    METADATA_DATE = Property::external_date("xmp:MetadataDate");
    MODIFY_DATE = Property::external_date("xmp:ModifyDate");
    NICKNAME = Property::external_text("xmp:NickName");
    RATING = Property::external_integer("xmp:Rating");
    TITLE = Property::external_text("xmp:Title");
}
