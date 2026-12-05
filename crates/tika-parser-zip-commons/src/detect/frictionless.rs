// SPDX-License-Identifier: Apache-2.0

//! `FrictionlessPackageDetector`: Frictionless data packages and web
//! archive collections (WACZ).

use std::collections::HashSet;
use std::io::{self, Read};

use tika_commons_compress::archivers::zip::{ZipArchiveEntry, ZipFile};
use tika_core::io::TikaInputStream;
use tika_core::mime::MediaType;

use super::{StreamingDetectContext, ZipContainerDetector, application};

/// `FrictionlessPackageDetector`.
#[derive(Debug, Default)]
pub struct FrictionlessPackageDetector;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Parts {
    Package,
    WaczArchive,
    WaczIndexes,
    WaczPages,
}

/// `Counter`: the parts seen.
#[derive(Default)]
struct Counter {
    parts: HashSet<Parts>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found {
    Wacz,
    DataPackage,
}

impl Found {
    fn media_type(self) -> MediaType {
        match self {
            Found::Wacz => application("x-wacz"),
            Found::DataPackage => application("x-vnd.datapackage+zip"),
        }
    }
}

fn update_counter(zae: &ZipArchiveEntry, counter: &mut Counter) {
    let name = zae.get_name();
    let part = if name.starts_with("archive/") {
        Parts::WaczArchive
    } else if name.starts_with("indexes/") {
        Parts::WaczIndexes
    } else if name.starts_with("pages/") {
        Parts::WaczPages
    } else if name == "datapackage.json" {
        Parts::Package
    } else {
        return;
    };
    counter.parts.insert(part);
}

/// `getMediaType(counter)`.
fn get_media_type(counter: Option<&Counter>) -> Option<Found> {
    let parts = &counter?.parts;
    if parts.contains(&Parts::Package) {
        if parts.len() == 1 {
            return Some(Found::DataPackage);
        }
        // heuristic: all the parts may be required
        if parts.contains(&Parts::WaczArchive)
            || parts.contains(&Parts::WaczIndexes) && parts.contains(&Parts::WaczPages)
        {
            return Some(Found::Wacz);
        }
    }
    None
}

impl ZipContainerDetector for FrictionlessPackageDetector {
    fn detect(&self, zip: &ZipFile, _tis: &mut TikaInputStream) -> io::Result<Option<MediaType>> {
        let mut counter = Counter::default();
        for zae in zip.get_entries() {
            update_counter(zae, &mut counter);
            if get_media_type(Some(&counter)) == Some(Found::Wacz) {
                return Ok(Some(Found::Wacz.media_type()));
            }
        }
        Ok(get_media_type(Some(&counter)).map(Found::media_type))
    }

    fn streaming_detect_update(
        &self,
        zae: &ZipArchiveEntry,
        _zis: &mut dyn Read,
        detect_context: &mut StreamingDetectContext,
    ) -> io::Result<Option<MediaType>> {
        let counter = detect_context.get_or_insert_with(Counter::default);
        update_counter(zae, counter);
        Ok((get_media_type(Some(counter)) == Some(Found::Wacz)).then(|| Found::Wacz.media_type()))
    }

    fn streaming_detect_final(
        &self,
        detect_context: &mut StreamingDetectContext,
    ) -> Option<MediaType> {
        get_media_type(detect_context.get::<Counter>()).map(Found::media_type)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.detect.zip.FrictionlessPackageDetector"
    }
}
