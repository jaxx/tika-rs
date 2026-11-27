// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.DublinCore`.

use super::Property;

pub const NAMESPACE_URI_DC: &str = "http://purl.org/dc/elements/1.1/";
pub const NAMESPACE_URI_DC_TERMS: &str = "http://purl.org/dc/terms/";
pub const PREFIX_DC: &str = "dc";
pub const PREFIX_DC_TERMS: &str = "dcterms";

properties! {
    FORMAT = Property::internal_text("dc:format");
    IDENTIFIER = Property::internal_text_bag("dc:identifier");
    MODIFIED = Property::internal_date("dcterms:modified");
    CONTRIBUTOR = Property::internal_text_bag("dc:contributor");
    COVERAGE = Property::internal_text_bag("dc:coverage");
    CREATOR = Property::internal_text_bag("dc:creator");
    CREATED = Property::internal_date("dcterms:created");
    DATE = Property::internal_date("dc:date");
    DESCRIPTION = Property::internal_text_bag("dc:description");
    LANGUAGE = Property::internal_text_bag("dc:language");
    PUBLISHER = Property::internal_text_bag("dc:publisher");
    RELATION = Property::internal_text_bag("dc:relation");
    RIGHTS = Property::internal_text_bag("dc:rights");
    SOURCE = Property::internal_text_bag("dc:source");
    SUBJECT = Property::internal_text_bag("dc:subject");
    TITLE = Property::internal_text_bag("dc:title");
    TYPE = Property::internal_text_bag("dc:type");
}
