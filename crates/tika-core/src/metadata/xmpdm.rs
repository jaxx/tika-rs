// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.XMPDM` (XMP Dynamic Media).

use super::Property;

properties! {
    ABS_PEAK_AUDIO_FILE_PATH = Property::internal_uri("xmpDM:absPeakAudioFilePath");
    ALBUM = Property::external_text("xmpDM:album");
    ALT_TAPE_NAME = Property::external_text("xmpDM:altTapeName");
    ARTIST = Property::external_text("xmpDM:artist");
    ALBUM_ARTIST = Property::external_text("xmpDM:albumArtist");
    AUDIO_MOD_DATE = Property::internal_date("xmpDM:audioModDate");
    AUDIO_SAMPLE_RATE = Property::internal_integer("xmpDM:audioSampleRate");
    AUDIO_SAMPLE_TYPE = Property::internal_closed_choice(
        "xmpDM:audioSampleType",
        &["8Int", "16Int", "32Int", "32Float"],
    );
    AUDIO_CHANNEL_TYPE = Property::internal_closed_choice(
        "xmpDM:audioChannelType",
        &["Mono", "Stereo", "5.1", "7.1"],
    );
    AUDIO_COMPRESSOR = Property::internal_text("xmpDM:audioCompressor");
    COMPILATION = Property::external_integer("xmpDM:compilation");
    COMPOSER = Property::external_text("xmpDM:composer");
    COPYRIGHT = Property::external_text("xmpDM:copyright");
    DISC_NUMBER = Property::external_integer("xmpDM:discNumber");
    DURATION = Property::external_real("xmpDM:duration");
    ENGINEER = Property::external_text("xmpDM:engineer");
    FILE_DATA_RATE = Property::internal_rational("xmpDM:fileDataRate");
    GENRE = Property::external_text("xmpDM:genre");
    INSTRUMENT = Property::external_text("xmpDM:instrument");
    KEY = Property::internal_closed_choice(
        "xmpDM:key",
        &["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"],
    );
    LOG_COMMENT = Property::external_text_bag("xmpDM:logComment");
    LOOP = Property::internal_boolean("xmpDM:loop");
    NUMBER_OF_BEATS = Property::internal_real("xmpDM:numberOfBeats");
    METADATA_MOD_DATE = Property::internal_date("xmpDM:metadataModDate");
    PULL_DOWN = Property::internal_closed_choice(
        "xmpDM:pullDown",
        &[
            "WSSWW", "SSWWW", "SWWWS", "WWWSS", "WWSSW", "WSSWW_24p", "SSWWW_24p", "SWWWS_24p",
            "WWWSS_24p", "WWSSW_24p",
        ],
    );
    RELATIVE_PEAK_AUDIO_FILE_PATH = Property::internal_uri("xmpDM:relativePeakAudioFilePath");
    RELEASE_DATE = Property::external_date("xmpDM:releaseDate");
    SCALE_TYPE = Property::internal_closed_choice(
        "xmpDM:scaleType",
        &["Major", "Minor", "Both", "Neither"],
    );
    SCENE = Property::external_text("xmpDM:scene");
    SHOT_DATE = Property::external_date("xmpDM:shotDate");
    SHOT_LOCATION = Property::external_text("xmpDM:shotLocation");
    SHOT_NAME = Property::external_text("xmpDM:shotName");
    SPEAKER_PLACEMENT = Property::external_text("xmpDM:speakerPlacement");
    STRETCH_MODE = Property::internal_closed_choice(
        "xmpDM:stretchMode",
        &["Fixed length", "Time-Scale", "Resample", "Beat Splice", "Hybrid"],
    );
    TAPE_NAME = Property::external_text("xmpDM:tapeName");
    TEMPO = Property::internal_real("xmpDM:tempo");
    TIME_SIGNATURE = Property::internal_closed_choice(
        "xmpDM:timeSignature",
        &["2/4", "3/4", "4/4", "5/4", "7/4", "6/8", "9/8", "12/8", "other"],
    );
    TRACK_NUMBER = Property::external_integer("xmpDM:trackNumber");
    VIDEO_ALPHA_MODE = Property::external_closed_choice(
        "xmpDM:videoAlphaMode",
        &["straight", "pre-multiplied"],
    );
    VIDEO_ALPHA_UNITY_IS_TRANSPARENT =
        Property::internal_boolean("xmpDM:videoAlphaUnityIsTransparent");
    VIDEO_COLOR_SPACE = Property::internal_closed_choice(
        "xmpDM:videoColorSpace",
        &["sRGB", "CCIR-601", "CCIR-709"],
    );
    VIDEO_COMPRESSOR = Property::internal_text("xmpDM:videoCompressor");
    VIDEO_FIELD_ORDER = Property::internal_closed_choice(
        "xmpDM:videoFieldOrder",
        &["Upper", "Lower", "Progressive"],
    );
    VIDEO_FRAME_RATE =
        Property::internal_open_choice("xmpDM:videoFrameRate", &["24", "NTSC", "PAL"]);
    VIDEO_MOD_DATE = Property::internal_date("xmpDM:videoModDate");
    VIDEO_PIXEL_DEPTH = Property::internal_closed_choice(
        "xmpDM:videoPixelDepth",
        &["8Int", "16Int", "32Int", "32Float"],
    );
    VIDEO_PIXEL_ASPECT_RATIO = Property::internal_rational("xmpDM:videoPixelAspectRatio");
}
