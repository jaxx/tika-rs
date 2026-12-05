// SPDX-License-Identifier: Apache-2.0

//! Shared test helpers (`TikaTest` on the module's test class path).

#![allow(dead_code)]

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tika_core::detect::{DefaultDetector, Detector};
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties as tcp};
use tika_core::parser::{AutoDetectParser, ParseContext, Parser, RecursiveParserWrapper};
use tika_core::sax::{BasicContentHandlerFactory, HandlerType, RecursiveParserWrapperHandler};
use tika_parser_zip_commons::DefaultZipContainerDetector;
use zip::write::{SimpleFileOptions, ZipWriter};

pub fn test_document(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/test-documents")
        .join(name)
}

pub fn document_stream(name: &str) -> TikaInputStream {
    TikaInputStream::from_path(&test_document(name)).unwrap()
}

/// The `DefaultDetector` the module's test class path loads.
pub fn default_detector() -> Arc<dyn Detector> {
    Arc::new(DefaultDetector::with_detectors(
        None,
        tika_parser_zip_commons::detectors(),
        &[],
    ))
}

/// `TikaTest.AUTO_DETECT_PARSER`: no parser for zips on this class path,
/// so the content type is the detected one.
pub fn auto_detect_parser() -> Arc<dyn Parser> {
    Arc::new(AutoDetectParser::with_detector(default_detector()))
}

/// `getRecursiveMetadata(tis, parser, metadata, context, true)`.
pub fn get_recursive_metadata_of(
    tis: &mut TikaInputStream,
    mut metadata: Metadata,
) -> Vec<Metadata> {
    let wrapper = RecursiveParserWrapper::new(auto_detect_parser());
    let factory = Arc::new(BasicContentHandlerFactory::new(HandlerType::Xml, -1));
    let mut handler = RecursiveParserWrapperHandler::new(factory);
    wrapper
        .parse(tis, &mut handler, &mut metadata, &mut ParseContext::new())
        .unwrap();
    handler.get_metadata_list()
}

/// `getRecursiveMetadata(fileName)`.
pub fn get_recursive_metadata(name: &str) -> Vec<Metadata> {
    let mut metadata = Metadata::new();
    metadata.set(&tcp::RESOURCE_NAME_KEY, name);
    get_recursive_metadata_of(&mut document_stream(name), metadata)
}

pub fn content_type(m: &Metadata) -> Option<&str> {
    m.get(&http_headers::CONTENT_TYPE)
}

/// A zip of `(name, content, stored)` entries (Java's `ZipOutputStream`).
pub fn zip_of(entries: &[(&str, &[u8], bool)]) -> Vec<u8> {
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content, stored) in entries {
        let method = if *stored {
            zip::CompressionMethod::Stored
        } else {
            zip::CompressionMethod::Deflated
        };
        w.start_file(
            *name,
            SimpleFileOptions::default().compression_method(method),
        )
        .unwrap();
        w.write_all(content).unwrap();
    }
    w.finish().unwrap().into_inner()
}

/// `new DefaultZipContainerDetector().detect(TikaInputStream.get(bytes), ...)`.
pub fn detect_bytes(bytes: Vec<u8>) -> String {
    let mut tis = TikaInputStream::from_bytes(bytes);
    DefaultZipContainerDetector::new()
        .detect(Some(&mut tis), &mut Metadata::new(), &ParseContext::new())
        .unwrap()
        .to_string()
}
