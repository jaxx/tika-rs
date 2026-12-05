// SPDX-License-Identifier: Apache-2.0

//! `GeoGebraDetector`: GeoGebra files, slides and tools.

use std::io::{self, Read};
use std::sync::LazyLock;

use regex::Regex;
use tika_commons_compress::archivers::zip::{ZipArchiveEntry, ZipFile};
use tika_core::io::TikaInputStream;
use tika_core::mime::MediaType;

use super::{StreamingDetectContext, ZipContainerDetector, application};

const GEOGEBRA_XML: &str = "geogebra.xml";
const MACRO_XML: &str = "geogebra_macro.xml";
const STRUCTURE_JSON: &str = "structure.json";
/// Java's `\d` is ASCII.
static SLIDE_XML_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^_slide[0-9]+/geogebra\.xml$").expect("valid pattern"));

/// `GeoGebraDetector`.
#[derive(Debug, Default)]
pub struct GeoGebraDetector;

fn is_slide_xml(name: &str) -> bool {
    SLIDE_XML_PATTERN.is_match(name)
}

/// `Names`: the GeoGebra entries seen.
#[derive(Default)]
struct Names {
    geogebra_xml: bool,
    macro_xml: bool,
    structure_json: bool,
    slide_xml: bool,
}

impl Names {
    fn update(&mut self, name: &str) {
        if name == GEOGEBRA_XML {
            self.geogebra_xml = true;
        } else if name == MACRO_XML {
            self.macro_xml = true;
        } else if name == STRUCTURE_JSON {
            self.structure_json = true;
        } else if is_slide_xml(name) {
            self.slide_xml = true;
        }
    }

    fn decide(&self) -> Option<MediaType> {
        if self.structure_json && self.slide_xml {
            return Some(application("vnd.geogebra.slides"));
        }
        if self.geogebra_xml {
            return Some(application("vnd.geogebra.file"));
        }
        if self.macro_xml {
            return Some(application("vnd.geogebra.tool"));
        }
        None
    }
}

impl ZipContainerDetector for GeoGebraDetector {
    fn detect(&self, zip: &ZipFile, _tis: &mut TikaInputStream) -> io::Result<Option<MediaType>> {
        // this runs for every zip: look the root names up and walk the
        // entries for a slide only when there is a structure.json
        let mut names = Names {
            geogebra_xml: zip.get_entry(GEOGEBRA_XML).is_some(),
            macro_xml: zip.get_entry(MACRO_XML).is_some(),
            structure_json: zip.get_entry(STRUCTURE_JSON).is_some(),
            slide_xml: false,
        };
        if names.structure_json {
            names.slide_xml = zip.get_entries().iter().any(|e| is_slide_xml(e.get_name()));
        }
        Ok(names.decide())
    }

    fn streaming_detect_update(
        &self,
        zae: &ZipArchiveEntry,
        _zis: &mut dyn Read,
        detect_context: &mut StreamingDetectContext,
    ) -> io::Result<Option<MediaType>> {
        detect_context
            .get_or_insert_with(Names::default)
            .update(zae.get_name());
        Ok(None)
    }

    fn streaming_detect_final(
        &self,
        detect_context: &mut StreamingDetectContext,
    ) -> Option<MediaType> {
        detect_context.get::<Names>().and_then(Names::decide)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.detect.zip.GeoGebraDetector"
    }
}
