// SPDX-License-Identifier: Apache-2.0

//! `KMZDetector`: Google Earth KMZ, one `.kml` at the root.

use std::io::{self, Read};

use tika_commons_compress::archivers::zip::{ZipArchiveEntry, ZipFile};
use tika_core::io::TikaInputStream;
use tika_core::mime::MediaType;

use super::{PackageConstants, StreamingDetectContext, ZipContainerDetector};

/// `KMZDetector`.
#[derive(Debug, Default)]
pub struct KMZDetector;

/// `KMLCounter`.
#[derive(Default)]
struct KmlCounter(i32);

fn at_root(name: &str) -> bool {
    !name.contains('/') && !name.contains('\\')
}

impl ZipContainerDetector for KMZDetector {
    fn detect(&self, zip: &ZipFile, _tis: &mut TikaInputStream) -> io::Result<Option<MediaType>> {
        let mut kml_count = 0;
        for entry in zip.get_entries() {
            let name = entry.get_name();
            if !entry.is_directory() && at_root(name) {
                if name.to_lowercase().ends_with(".kml") {
                    kml_count += 1;
                }
                if kml_count > 1 {
                    return Ok(None);
                }
            }
        }
        Ok((kml_count == 1).then(PackageConstants::kmz))
    }

    fn streaming_detect_update(
        &self,
        zae: &ZipArchiveEntry,
        _zis: &mut dyn Read,
        detect_context: &mut StreamingDetectContext,
    ) -> io::Result<Option<MediaType>> {
        // directories are counted here (Java checks only the name)
        let name = zae.get_name();
        if !at_root(name) {
            return Ok(None);
        }
        if name.to_lowercase().ends_with(".kml") {
            detect_context.get_or_insert_with(KmlCounter::default).0 += 1;
        }
        Ok(None)
    }

    fn streaming_detect_final(
        &self,
        detect_context: &mut StreamingDetectContext,
    ) -> Option<MediaType> {
        detect_context
            .get::<KmlCounter>()
            .filter(|c| c.0 == 1)
            .map(|_| PackageConstants::kmz())
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.detect.zip.KMZDetector"
    }
}
