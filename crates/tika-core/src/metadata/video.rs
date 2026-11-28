// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.Video`.
//!
//! Video metadata properties that have no suitable XMPDM equivalent. See
//! TIKA-4800.

use super::Property;

properties! {
    /// Frame rate in frames per second. `XMPDM.VIDEO_FRAME_RATE` is a
    /// closed-choice text field (24, NTSC, PAL) and cannot carry an arbitrary
    /// measured rate.
    FRAME_RATE = Property::internal_real("video:frame-rate");
    /// Average bitrate in bits per second, from the video track's BitRateBox
    /// ('btrt'). A per-stream value: in a file with several video tracks it
    /// reflects the last one.
    BITRATE = Property::internal_integer("video:bitrate");
    /// The video track's codec as a four-character code (FourCC), as used by
    /// QuickTime/MP4 sample descriptions, AVI and other containers: e.g.
    /// "avc1" for H.264, "hvc1"/"hev1" for HEVC. For protected MP4 streams
    /// this is the original codec named by the protection scheme info
    /// ('sinf'/'frma'), or the protected sample entry format ("encv"/"drmi")
    /// if there is none. Trailing padding spaces are trimmed and non-printable
    /// codes are not exposed. A per-stream value: with several video tracks or
    /// sample entries it reflects the last one.
    FOURCC = Property::internal_text("video:fourcc");
}
