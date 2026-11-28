// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.XMPTIFF`.
//!
//! Metadata keys for values that derive strictly from the XMP `tiff:` /
//! `exif:` schemas, mirroring `TIFF`. Tika folds these into the canonical
//! `TIFF` keys, where the same value can also arrive from binary EXIF; these
//! parallel keys preserve provenance so a consumer can distinguish an
//! XMP-sourced value from a binary one.
//!
//! Same pattern as `XMPDC`. Deliberately not implemented by `Metadata`;
//! reference it directly.

use super::Property;

pub const PREFIX_TIFF: &str = "xmp:tiff";
pub const PREFIX_EXIF: &str = "xmp:exif";

properties! {
    EQUIPMENT_MAKE = Property::internal_text("xmp:tiff:Make");
    EQUIPMENT_MODEL = Property::internal_text("xmp:tiff:Model");
    SOFTWARE = Property::internal_text("xmp:tiff:Software");
    IMAGE_WIDTH = Property::internal_integer("xmp:tiff:ImageWidth");
    IMAGE_LENGTH = Property::internal_integer("xmp:tiff:ImageLength");
    BITS_PER_SAMPLE = Property::internal_integer_sequence("xmp:tiff:BitsPerSample");
    SAMPLES_PER_PIXEL = Property::internal_integer("xmp:tiff:SamplesPerPixel");
    ORIENTATION = Property::internal_text("xmp:tiff:Orientation");
    ORIGINAL_DATE = Property::internal_date("xmp:exif:DateTimeOriginal");
    ISO_SPEED_RATINGS = Property::internal_integer_sequence("xmp:exif:IsoSpeedRatings");
    /// Valid image width; folded into canonical `TIFF.IMAGE_WIDTH`.
    PIXEL_X_DIMENSION = Property::internal_integer("xmp:exif:PixelXDimension");
    /// Valid image height; folded into canonical `TIFF.IMAGE_LENGTH`.
    PIXEL_Y_DIMENSION = Property::internal_integer("xmp:exif:PixelYDimension");
}
