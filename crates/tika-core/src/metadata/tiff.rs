// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.TIFF`.

use super::Property;

properties! {
    BITS_PER_SAMPLE = Property::internal_integer_sequence("tiff:BitsPerSample");
    IMAGE_LENGTH = Property::internal_integer("tiff:ImageLength");
    IMAGE_WIDTH = Property::internal_integer("tiff:ImageWidth");
    SAMPLES_PER_PIXEL = Property::internal_integer("tiff:SamplesPerPixel");
    FLASH_FIRED = Property::internal_boolean("exif:Flash");
    EXPOSURE_TIME = Property::internal_rational("exif:ExposureTime");
    F_NUMBER = Property::internal_rational("exif:FNumber");
    FOCAL_LENGTH = Property::internal_rational("exif:FocalLength");
    ISO_SPEED_RATINGS = Property::internal_integer_sequence("exif:IsoSpeedRatings");
    EQUIPMENT_MAKE = Property::internal_text("tiff:Make");
    EQUIPMENT_MODEL = Property::internal_text("tiff:Model");
    SOFTWARE = Property::internal_text("tiff:Software");
    ORIENTATION = Property::internal_closed_choice(
        "tiff:Orientation",
        &["1", "2", "3", "4", "5", "6", "7", "8"],
    );
    RESOLUTION_HORIZONTAL = Property::internal_rational("tiff:XResolution");
    RESOLUTION_VERTICAL = Property::internal_rational("tiff:YResolution");
    RESOLUTION_UNIT = Property::internal_closed_choice("tiff:ResolutionUnit", &["Inch", "cm"]);
    ORIGINAL_DATE = Property::internal_date("exif:DateTimeOriginal");
    EXIF_PAGE_COUNT = Property::external_integer("exif:PageCount");
    SERIAL_NUMBER = Property::internal_text("aux:SerialNumber");
    LENS = Property::internal_text("aux:Lens");
    LENS_INFO = Property::internal_text("aux:LensInfo");
    LENS_ID = Property::internal_text("aux:LensID");
}
