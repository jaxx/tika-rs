// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.Photoshop`.
//!
//! XMP Photoshop metadata schema.
//!
//! A collection of property constants for the Photo Metadata properties
//! defined in the XMP Photoshop standard.

use super::Property;

pub const NAMESPACE_URI_PHOTOSHOP: &str = "http://ns.adobe.com/photoshop/1.0/";
pub const PREFIX_PHOTOSHOP: &str = "photoshop";
pub const _COLOR_MODE_CHOICES_INDEXED: [&str; 13] = [
    "Bitmap",
    "Greyscale",
    "Indexed Colour",
    "RGB Color",
    "CMYK Colour",
    "Multi-Channel",
    "Duotone",
    "LAB Colour",
    "reserved",
    "reserved",
    "YCbCr Colour",
    "YCgCo Colour",
    "YCbCrK Colour",
];

properties! {
    AUTHORS_POSITION = Property::internal_text("photoshop:AuthorsPosition");
    COLOR_MODE = Property::internal_closed_choice("photoshop:ColorMode", &["Bitmap", "CMYK Colour", "Duotone", "Greyscale", "Indexed Colour", "LAB Colour", "Multi-Channel", "RGB Color", "YCbCr Colour", "YCbCrK Colour", "YCgCo Colour", "reserved"]);
    ICC_PROFILE = Property::internal_text("photoshop:ICCProfile");
    CAPTION_WRITER = Property::internal_text("photoshop:CaptionWriter");
    CATEGORY = Property::internal_text("photoshop:Category");
    CITY = Property::internal_text("photoshop:City");
    COUNTRY = Property::internal_text("photoshop:Country");
    CREDIT = Property::internal_text("photoshop:Credit");
    DATE_CREATED = Property::internal_date("photoshop:DateCreated");
    HEADLINE = Property::internal_text("photoshop:Headline");
    INSTRUCTIONS = Property::internal_text("photoshop:Instructions");
    SOURCE = Property::internal_text("photoshop:Source");
    STATE = Property::internal_text("photoshop:State");
    SUPPLEMENTAL_CATEGORIES = Property::internal_text_bag("photoshop:SupplementalCategories");
    TRANSMISSION_REFERENCE = Property::internal_text("photoshop:TransmissionReference");
    URGENCY = Property::internal_text("photoshop:Urgency");
}
