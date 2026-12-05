// SPDX-License-Identifier: Apache-2.0

//! `JarDetector`: jars and the archives built on them (APK, WAR, EAR,
//! AAB).

use std::io::{self, Read};

use tika_commons_compress::archivers::zip::{ZipArchiveEntry, ZipFile};
use tika_core::io::TikaInputStream;
use tika_core::mime::MediaType;

use super::{StreamingDetectContext, ZipContainerDetector, application};

/// `JarDetector`.
#[derive(Debug, Default)]
pub struct JarDetector;

/// `SeenManifest`: the streamed entries included `META-INF/MANIFEST.MF`.
struct SeenManifest;

impl ZipContainerDetector for JarDetector {
    fn detect(&self, zip: &ZipFile, _tis: &mut TikaInputStream) -> io::Result<Option<MediaType>> {
        let has = |name: &str| zip.get_entry(name).is_some();
        if has("META-INF/MANIFEST.MF") {
            // It's a Jar file, or something based on Jar
            if has("AndroidManifest.xml") {
                return Ok(Some(application("vnd.android.package-archive")));
            }
            if has("WEB-INF/") {
                return Ok(Some(application("x-tika-java-web-archive")));
            }
            if has("META-INF/application.xml") {
                return Ok(Some(application("x-tika-java-enterprise-archive")));
            }
            // AAB archive (Java's type for it, as is)
            if has("base/manifest/AndroidManifest.xml") {
                return Ok(Some(application("x-authorware-bin")));
            }
            return Ok(Some(application("java-archive")));
        }
        // Some Android APKs miss the default Manifest
        if has("AndroidManifest.xml") {
            return Ok(Some(application("vnd.android.package-archive")));
        }
        Ok(None)
    }

    fn streaming_detect_update(
        &self,
        zae: &ZipArchiveEntry,
        _zis: &mut dyn Read,
        detect_context: &mut StreamingDetectContext,
    ) -> io::Result<Option<MediaType>> {
        let name = zae.get_name();
        if name == "AndroidManifest.xml" {
            return Ok(Some(application("vnd.android.package-archive")));
        } else if name == "base/manifest/AndroidManifest.xml" {
            return Ok(Some(application("x-authorware-bin")));
        } else if name == "META-INF/MANIFEST.MF" {
            detect_context.set(Some(SeenManifest));
        }
        if detect_context.get::<SeenManifest>().is_some() {
            if name == "WEB-INF/" {
                return Ok(Some(application("x-tika-java-web-archive")));
            }
            if name == "META-INF/application.xml" {
                return Ok(Some(application("x-tika-java-enterprise-archive")));
            }
        }
        Ok(None)
    }

    fn streaming_detect_final(
        &self,
        detect_context: &mut StreamingDetectContext,
    ) -> Option<MediaType> {
        detect_context
            .get::<SeenManifest>()
            .map(|_| application("java-archive"))
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.detect.zip.JarDetector"
    }
}
