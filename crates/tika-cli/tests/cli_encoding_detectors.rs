// SPDX-License-Identifier: Apache-2.0

//! The encoding detectors tika-app finds, and their injection into the
//! parsers the CLI loads (Java: `TikaLoader`'s `EncodingDetectorLoader`
//! and `ParserLoader`).

use std::collections::BTreeSet;
use std::io;
use std::sync::Arc;

use tika_cli::{TikaCli, default_encoding_detectors};
use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::mime::MediaType;
use tika_core::parser::{AbstractEncodingDetectorParser, ParseContext, Parser};
use tika_core::sax::ContentHandler;

/// `new DefaultEncodingDetector().getDetectors()` on tika-app's class path
/// (`tools/registry/EncodingDetectorsProbe.java`; `TikaLoader.loadDefault()
/// .loadEncodingDetectors()` gives the same).
const JAVA_ORDER: [&str; 5] = [
    "org.apache.tika.detect.html.HtmlEncodingDetector",
    "org.apache.tika.ml.chardetect.MojibusterEncodingDetector",
    "org.apache.tika.ml.junkdetect.JunkFilterEncodingDetector",
    "org.apache.tika.detect.BOMDetector",
    "org.apache.tika.detect.MetadataCharsetDetector",
];

#[test]
fn default_encoding_detectors_are_tika_apps() {
    let names: Vec<&str> = default_encoding_detectors()
        .iter()
        .map(|d| d.class_name())
        .collect();
    assert_eq!(JAVA_ORDER.to_vec(), names);
}

/// A parser with an encoding-detector slot (a TXT-parser-like stand-in).
#[derive(Debug, Default)]
struct TextLike(AbstractEncodingDetectorParser);

impl Parser for TextLike {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::new()
    }

    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        _handler: &mut dyn ContentHandler,
        _metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        Ok(())
    }

    fn as_encoding_detector_parser(&self) -> Option<&AbstractEncodingDetectorParser> {
        Some(&self.0)
    }
}

#[test]
fn loaded_parsers_get_the_default_encoding_detector() {
    let parser = Arc::new(TextLike::default());
    let mut out = Vec::new();
    let mut cli = TikaCli::new(&mut out, Box::new(io::empty()));
    cli.set_parsers(vec![parser.clone()]);
    cli.process("--list-parsers").unwrap();
    // the full chain: Mojibuster detects what tika-core's detectors
    // alone (the lazy default) leave undetected
    let detector = parser.0.get_encoding_detector();
    let mut metadata = Metadata::new();
    let mut tis =
        TikaInputStream::from_bytes("Le café du coin ouvre à neuf heures.".as_bytes().to_vec());
    let results = detector
        .detect(Some(&mut tis), &mut metadata, &mut ParseContext::new())
        .unwrap();
    assert_eq!("UTF-8", results[0].get_charset().name());
    let undetected = TextLike::default()
        .0
        .get_encoding_detector()
        .detect(
            Some(&mut TikaInputStream::from_bytes(
                "Le café".as_bytes().to_vec(),
            )),
            &mut Metadata::new(),
            &mut ParseContext::new(),
        )
        .unwrap();
    assert!(undetected.is_empty());
}
