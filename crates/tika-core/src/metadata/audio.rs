// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.Audio`.
//!
//! Audio metadata properties that have no XMPDM equivalent. XMPDM defines
//! `XMPDM.TRACK_NUMBER` and `XMPDM.DISC_NUMBER` but no properties for the
//! totals, although the common audio containers all carry them. See TIKA-4779.

use super::Property;

properties! {
    /// Total number of tracks on the album / in the set (MP4 'trkn' second
    /// value, ID3 TRCK "n/total", Vorbis TRACKTOTAL).
    TRACK_COUNT = Property::internal_integer("audio:track-count");
    /// Total number of discs in the set (MP4 'disk' second value, ID3 TPOS
    /// "n/total", Vorbis DISCTOTAL).
    DISC_COUNT = Property::internal_integer("audio:disc-count");
    /// The track value exactly as tagged (e.g. "3/12" or a non-numeric form
    /// like vinyl "A1"). `XMPDM.TRACK_NUMBER` only receives clean integers, so
    /// nothing is lost.
    RAW_TRACK_NUMBER = Property::internal_text("audio:raw-track-number");
    /// The disc value exactly as tagged, see `RAW_TRACK_NUMBER`.
    RAW_DISC_NUMBER = Property::internal_text("audio:raw-disc-number");
    /// Average or nominal bitrate in bits per second (averaged over the MP3
    /// frames, the Vorbis nominal bitrate, or the MP4 'esds' average bitrate).
    /// A per-stream value: in a file with several audio tracks it reflects the
    /// last sound track's sample description.
    BITRATE = Property::internal_integer("audio:bitrate");
    /// True if the stream is variable bitrate: the MP3 frames declare
    /// differing bitrates, or the Vorbis identification header does not
    /// declare one fixed rate for upper, nominal and lower.
    IS_VARIABLE_BITRATE = Property::internal_boolean("audio:is-variable-bitrate");
    /// True if the container declares DRM protection through a protected
    /// sample entry format such as 'drms' or 'enca'. A file-level flag: any
    /// protected audio track sets it. Only set when protection is detected.
    HAS_DRM = Property::internal_boolean("audio:has-drm");
    /// Number of audio channels (e.g. 2 for stereo).
    /// `XMPDM.AUDIO_CHANNEL_TYPE` only distinguishes Mono from Stereo and
    /// cannot represent more than two channels. A per-stream value, see
    /// `BITRATE`.
    CHANNELS = Property::internal_integer("audio:channels");
    /// Audio sample size in bits (e.g. 16). A per-stream value, see `BITRATE`.
    BITS_PER_SAMPLE = Property::internal_integer("audio:bits-per-sample");
    /// The audio track's codec as a four-character code (FourCC), as used by
    /// QuickTime/MP4 sample descriptions, AVI and other containers: e.g.
    /// "mp4a" for MPEG-4 audio (AAC), "alac", "ac-3". For protected MP4
    /// streams, where `HAS_DRM` is also set, this is the original codec named
    /// by the protection scheme info ('sinf'/'frma'), or the protected sample
    /// entry format ("drms"/"enca") if there is none. Trailing padding spaces
    /// are trimmed and non-printable codes are not exposed. A per-stream
    /// value: with several audio tracks or sample entries it reflects the last
    /// one.
    FOURCC = Property::internal_text("audio:fourcc");
    /// The raw javax.sound encoding name (e.g. "PCM_SIGNED"), as reported by
    /// {@code AudioFormat#getEncoding()} (AudioParser). Distinct from
    /// `XMPDM.AUDIO_SAMPLE_TYPE` (bit depth) and `XMPDM.AUDIO_COMPRESSOR`
    /// (codec name).
    ENCODING = Property::internal_text("audio:encoding");
    /// Stock "duration": playback duration in microseconds (java.lang.Long).
    SPI_DURATION = Property::internal_text("audio:spi-duration");
    /// Stock "author": name of the file's author.
    SPI_AUTHOR = Property::internal_text("audio:spi-author");
    /// Stock "title": title of the file.
    SPI_TITLE = Property::internal_text("audio:spi-title");
    /// Stock "copyright": copyright message.
    SPI_COPYRIGHT = Property::internal_text("audio:spi-copyright");
    /// Stock "date": date of the recording or release
    /// (java.util.Date#toString() form).
    SPI_DATE = Property::internal_text("audio:spi-date");
    /// Stock "comment": arbitrary text.
    SPI_COMMENT = Property::internal_text("audio:spi-comment");
    /// Stock "quality": encoding/conversion quality, 1..100.
    SPI_QUALITY = Property::internal_integer("audio:spi-quality");
}
