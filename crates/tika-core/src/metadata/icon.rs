// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.Icon`.
//!
//! Properties of Windows icon (ICO) and cursor (CUR) files, which hold several
//! images of one motif in different sizes and colour depths. The dimensions of
//! the largest image go to the `TIFF` properties.

use super::Property;

pub const ICON_PREFIX: &str = "icon:";

properties! {
    /// Number of images found in the container, the ones `IMAGES` lists. A
    /// damaged container may claim more than it holds.
    IMAGE_COUNT = Property::internal_integer("icon:image-count");
    /// One value per image, in container order: `WIDTHxHEIGHT@BITSbpp
    /// ENCODING`, for example `32x32@32bpp bmp` or `256x256@32bpp png`. An
    /// image whose own header cannot be read is listed with the container's
    /// values for it and the encoding `unknown`; a colour depth that is not
    /// known is left out, as in `32x32 unknown`.
    IMAGES = Property::internal_text_bag("icon:images");
    /// Cursors only: the x coordinate of the hotspot of the image whose
    /// dimensions are reported, the pixel that clicks.
    HOTSPOT_X = Property::internal_integer("icon:hotspot-x");
    /// Cursors only: the y coordinate of the hotspot.
    HOTSPOT_Y = Property::internal_integer("icon:hotspot-y");
}
