// SPDX-License-Identifier: Apache-2.0

//! `org.apache.tika.detect.zip`: the archive and compressor detector and
//! the zip container detectors it runs.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt;
use std::io::{self, Read};
use std::sync::Arc;

use tika_commons_compress::archivers::zip::{ZipArchiveEntry, ZipFile};
use tika_core::io::TikaInputStream;
use tika_core::mime::MediaType;

mod app_package;
mod compressor_constants;
mod default_zip_container_detector;
mod frictionless;
mod geogebra;
mod ipa;
mod jar;
mod kmz;
mod open_document;
mod package_constants;
mod star_office;
mod streaming_zip_container_detector;
mod xpi;

pub use app_package::AppPackageDetector;
pub use compressor_constants::CompressorConstants;
pub use default_zip_container_detector::DefaultZipContainerDetector;
pub use frictionless::FrictionlessPackageDetector;
pub use geogebra::GeoGebraDetector;
pub use ipa::IPADetector;
pub use jar::JarDetector;
pub use kmz::KMZDetector;
pub use open_document::OpenDocumentDetector;
pub use package_constants::PackageConstants;
pub use star_office::StarOfficeDetector;
pub use streaming_zip_container_detector::StreamingZipContainerDetector;
pub use xpi::XPIDetector;

/// `ZipContainerDetector`: recognises one kind of zip-based package, from
/// the central directory ([`detect`](Self::detect)) or entry by entry
/// while streaming.
pub trait ZipContainerDetector: fmt::Debug + Send + Sync {
    /// `detect(zipFile, tis)`: `None` where Java returns `null`. The zip
    /// stays open (the caller owns it).
    fn detect(&self, zip: &ZipFile, tis: &mut TikaInputStream) -> io::Result<Option<MediaType>>;

    /// `streamingDetectUpdate(zae, zis, detectContext)`: `zis` reads the
    /// entry's data; state between entries goes in `detect_context`.
    fn streaming_detect_update(
        &self,
        zae: &ZipArchiveEntry,
        zis: &mut dyn Read,
        detect_context: &mut StreamingDetectContext,
    ) -> io::Result<Option<MediaType>>;

    /// `streamingDetectFinal(detectContext)`: the decision once the entries
    /// have all been seen.
    fn streaming_detect_final(
        &self,
        detect_context: &mut StreamingDetectContext,
    ) -> Option<MediaType>;

    /// The Java class name.
    fn class_name(&self) -> &'static str;
}

/// The zip container detectors in the order of this module's service
/// file (`META-INF/services/org.apache.tika.detect.zip.ZipContainerDetector`).
pub fn zip_container_detectors() -> Vec<Arc<dyn ZipContainerDetector>> {
    vec![
        Arc::new(IPADetector),
        Arc::new(JarDetector),
        Arc::new(KMZDetector),
        Arc::new(OpenDocumentDetector),
        Arc::new(StarOfficeDetector),
        Arc::new(FrictionlessPackageDetector),
        Arc::new(GeoGebraDetector),
        Arc::new(XPIDetector),
        Arc::new(AppPackageDetector),
    ]
}

/// `StreamingDetectContext`: per-archive state of the streaming
/// detectors, one value per type (Java keys it by class name).
#[derive(Default)]
pub struct StreamingDetectContext {
    context: HashMap<TypeId, Box<dyn Any + Send>>,
}

impl fmt::Debug for StreamingDetectContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StreamingDetectContext")
            .field("values", &self.context.len())
            .finish()
    }
}

impl StreamingDetectContext {
    pub fn new() -> Self {
        Self::default()
    }

    /// `set(key, value)`: `None` removes the value.
    pub fn set<T: Any + Send>(&mut self, value: Option<T>) {
        match value {
            Some(v) => {
                self.context.insert(TypeId::of::<T>(), Box::new(v));
            }
            None => {
                self.context.remove(&TypeId::of::<T>());
            }
        }
    }

    /// `get(key)`.
    pub fn get<T: Any + Send>(&self) -> Option<&T> {
        self.context
            .get(&TypeId::of::<T>())
            .and_then(|v| v.downcast_ref::<T>())
    }

    /// `get(key)` for updating the value in place.
    pub fn get_mut<T: Any + Send>(&mut self) -> Option<&mut T> {
        self.context
            .get_mut(&TypeId::of::<T>())
            .and_then(|v| v.downcast_mut::<T>())
    }

    /// `get(key)`, setting a new value first if there is none (the
    /// detectors' `if (x == null) { x = new X(); set(X.class, x); }`).
    pub fn get_or_insert_with<T: Any + Send>(&mut self, f: impl FnOnce() -> T) -> &mut T {
        self.context
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(f()))
            .downcast_mut::<T>()
            .expect("keyed by type")
    }

    /// `remove(key)`.
    pub fn remove<T: Any + Send>(&mut self) {
        self.context.remove(&TypeId::of::<T>());
    }
}

/// `MediaType.application(subtype)`.
pub(crate) fn application(subtype: &str) -> MediaType {
    MediaType::new("application", subtype)
}

/// `new String(bytes, UTF_8)` (the JDK's replacement of malformed input).
pub(crate) fn utf8_string(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => tika_core::java::nio::charset::Charset::for_name("UTF-8")
            .ok()
            .and_then(|c| c.decode(bytes))
            .unwrap_or_else(|| String::from_utf8_lossy(bytes).into_owned()),
    }
}

/// `IOUtils.copy(new BoundedInputStream(max, in), bos)`: up to `max`
/// bytes.
pub(crate) fn read_bounded(input: &mut dyn Read, max: u64) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    input.take(max).read_to_end(&mut out)?;
    Ok(out)
}
