// SPDX-License-Identifier: Apache-2.0

//! `PackageConstants`.

use tika_commons_compress::archivers::names;
use tika_core::mime::{APPLICATION_ZIP, MediaType, OCTET_STREAM};

use super::application;

/// `PackageConstants`: the media types of the archive formats
/// commons-compress detects.
#[derive(Debug)]
pub struct PackageConstants;

impl PackageConstants {
    pub fn zip() -> MediaType {
        APPLICATION_ZIP.clone()
    }
    pub fn jar() -> MediaType {
        application("java-archive")
    }
    pub fn ar() -> MediaType {
        application("x-archive")
    }
    pub fn arj() -> MediaType {
        application("x-arj")
    }
    pub fn cpio() -> MediaType {
        application("x-cpio")
    }
    pub fn dump() -> MediaType {
        application("x-tika-unix-dump")
    }
    pub fn tar() -> MediaType {
        application("x-tar")
    }
    pub fn sevenz() -> MediaType {
        application("x-7z-compressed")
    }
    pub fn tika_ooxml() -> MediaType {
        application("x-tika-ooxml")
    }
    pub fn gtar() -> MediaType {
        application("x-gtar")
    }
    pub fn kmz() -> MediaType {
        application("vnd.google-earth.kmz")
    }

    /// `getMediaType(name)`: the type of an `ArchiveStreamFactory` name,
    /// octet-stream for any other.
    pub fn get_media_type(name: &str) -> MediaType {
        match name {
            names::JAR => Self::jar(),
            names::ZIP => Self::zip(),
            names::AR => Self::ar(),
            names::ARJ => Self::arj(),
            names::CPIO => Self::cpio(),
            names::DUMP => Self::dump(),
            names::TAR => Self::tar(),
            names::SEVEN_Z => Self::sevenz(),
            _ => OCTET_STREAM.clone(),
        }
    }
}
