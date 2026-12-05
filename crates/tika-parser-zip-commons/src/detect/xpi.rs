// SPDX-License-Identifier: Apache-2.0

//! `XPIDetector`: Mozilla extensions.

use std::io::{self, Read};

use tika_commons_compress::archivers::zip::{ZipArchiveEntry, ZipFile};
use tika_core::io::TikaInputStream;
use tika_core::mime::MediaType;

use super::{StreamingDetectContext, ZipContainerDetector, application};

const INSTALL_RDF: &str = "install.rdf";
const MOZILLA_RSA: &str = "META-INF/mozilla.rsa";

/// `XPIDetector`: an `install.rdf` or `META-INF/mozilla.rsa` entry.
#[derive(Debug, Default)]
pub struct XPIDetector;

fn xpi() -> MediaType {
    application("x-xpinstall")
}

impl ZipContainerDetector for XPIDetector {
    fn detect(&self, zip: &ZipFile, _tis: &mut TikaInputStream) -> io::Result<Option<MediaType>> {
        Ok(
            (zip.get_entry(INSTALL_RDF).is_some() || zip.get_entry(MOZILLA_RSA).is_some())
                .then(xpi),
        )
    }

    fn streaming_detect_update(
        &self,
        zae: &ZipArchiveEntry,
        _zis: &mut dyn Read,
        _detect_context: &mut StreamingDetectContext,
    ) -> io::Result<Option<MediaType>> {
        let name = zae.get_name();
        Ok((name == INSTALL_RDF || name == MOZILLA_RSA).then(xpi))
    }

    fn streaming_detect_final(
        &self,
        _detect_context: &mut StreamingDetectContext,
    ) -> Option<MediaType> {
        None
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.detect.zip.XPIDetector"
    }
}
