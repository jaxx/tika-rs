// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.Google`.
//!
//! Properties from the Google Photos XMP namespaces used by Motion Photos and
//! the legacy MicroVideo format. See the Motion Photo format.
//!
//! Files use the `Camera` (current) or `GCamera` (legacy) prefix, but the
//! namespace URI is the same; the image XMP handler maps by URI, so these keys
//! are stable regardless of prefix.

use super::Property;

pub const CAMERA_NS: &str = "http://ns.google.com/photos/1.0/camera/";
pub const CONTAINER_NS: &str = "http://ns.google.com/photos/1.0/container/";
pub const ITEM_NS: &str = "http://ns.google.com/photos/1.0/container/item/";

properties! {
    MOTION_PHOTO = Property::external_text("Camera:MotionPhoto");
    MOTION_PHOTO_VERSION = Property::external_text("Camera:MotionPhotoVersion");
    MOTION_PHOTO_PRESENTATION_TIMESTAMP_US = Property::external_text("Camera:MotionPhotoPresentationTimestampUs");
    MICRO_VIDEO = Property::external_text("Camera:MicroVideo");
    MICRO_VIDEO_VERSION = Property::external_text("Camera:MicroVideoVersion");
    MICRO_VIDEO_OFFSET = Property::external_text("Camera:MicroVideoOffset");
    MICRO_VIDEO_PRESENTATION_TIMESTAMP_US = Property::external_text("Camera:MicroVideoPresentationTimestampUs");
}
