// SPDX-License-Identifier: Apache-2.0

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use std::io::Read;
use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, file_system, http_headers, tika_core_properties as tcp};
use tika_core::mime::MediaType;
use tika_core::parser::{
    AutoDetectParser, DefaultParser, ParseContext, Parser, RecursiveParserWrapper,
};
use tika_core::sax::{
    BasicContentHandlerFactory, ContentHandler, HandlerType, RecursiveParserWrapperHandler,
    ToXmlContentHandler,
};

/// `TikaTest.AUTO_DETECT_PARSER` on the module's test class path: this
/// module's parsers and detector (no text parser).
pub fn auto_detect_parser() -> Arc<dyn Parser> {
    let default_parser =
        DefaultParser::with_encoding_detector(None, tika_parser_pkg::parsers(), None, &[]);
    let detector = Arc::new(tika_core::detect::DefaultDetector::with_detectors(
        None,
        tika_parser_pkg::detectors(),
        &[],
    ));
    Arc::new(AutoDetectParser::with_detector_and_parsers(
        detector,
        vec![Arc::new(default_parser)],
    ))
}

pub fn test_document(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/test-documents")
        .join(name)
}

/// `getResourceAsStream("/test-documents/" + name)`.
pub fn document_stream(name: &str) -> TikaInputStream {
    TikaInputStream::from_path(&test_document(name)).unwrap()
}

/// `XMLResult`.
pub struct XmlResult {
    pub xml: String,
    pub metadata: Metadata,
}

/// `getXML(fileName)`: through the `AutoDetectParser`, the resource name
/// set.
pub fn get_xml(name: &str) -> Result<XmlResult, TikaError> {
    let mut metadata = Metadata::new();
    metadata.set(&tcp::RESOURCE_NAME_KEY, name);
    let mut handler = ToXmlContentHandler::new();
    auto_detect_parser().parse(
        &mut document_stream(name),
        &mut handler,
        &mut metadata,
        &mut ParseContext::new(),
    )?;
    Ok(XmlResult {
        xml: ContentHandler::as_string(&handler),
        metadata,
    })
}

/// `getRecursiveMetadata(path, context, suppressException = false)`:
/// the `AutoDetectParser`, XML content.
pub fn get_recursive_metadata_path(path: &Path, mut context: ParseContext) -> Vec<Metadata> {
    let mut metadata = Metadata::new();
    let mut tis = TikaInputStream::from_path_with(path, &mut metadata).unwrap();
    let wrapper = RecursiveParserWrapper::new(auto_detect_parser());
    let factory = Arc::new(BasicContentHandlerFactory::new(HandlerType::Xml, -1));
    let mut handler = RecursiveParserWrapperHandler::new(factory);
    wrapper
        .parse(&mut tis, &mut handler, &mut metadata, &mut context)
        .unwrap();
    handler.get_metadata_list()
}

/// `getRecursiveMetadata(fileName)`.
pub fn get_recursive_metadata(name: &str) -> Vec<Metadata> {
    get_recursive_metadata_path(&test_document(name), ParseContext::new())
}

/// What `AbstractPkgTest.EmbeddedTrackingParser` saw.
#[derive(Debug, Default)]
pub struct Tracked {
    pub filenames: Vec<Option<String>>,
    pub mediatypes: Vec<Option<String>>,
    pub created_ats: Vec<Option<String>>,
    pub modified_ats: Vec<Option<String>>,
    pub last_seen_start: Vec<u8>,
}

/// `AbstractPkgTest.EmbeddedTrackingParser`: records each embedded
/// document's name, type and file-system times, and its first 32 bytes.
#[derive(Debug, Default, Clone)]
pub struct EmbeddedTrackingParser(pub Arc<Mutex<Tracked>>);

impl EmbeddedTrackingParser {
    pub fn tracked(&self) -> std::sync::MutexGuard<'_, Tracked> {
        self.0.lock().unwrap()
    }

    pub fn reset(&self) {
        *self.tracked() = Tracked::default();
    }

    /// `trackingContext`: this parser for the embedded documents.
    pub fn context(&self) -> ParseContext {
        let mut context = ParseContext::new();
        context.set::<Arc<dyn Parser>>(Some(Arc::new(self.clone())));
        context
    }
}

impl Parser for EmbeddedTrackingParser {
    fn get_supported_types(&self, context: &ParseContext) -> BTreeSet<MediaType> {
        // Cheat!
        auto_detect_parser().get_supported_types(context)
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        _handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let mut t = self.tracked();
        t.filenames
            .push(metadata.get(&tcp::RESOURCE_NAME_KEY).map(str::to_string));
        t.mediatypes.push(
            metadata
                .get(&http_headers::CONTENT_TYPE)
                .map(str::to_string),
        );
        assert_eq!(None, metadata.get(&tcp::CREATED));
        assert_eq!(None, metadata.get(&tcp::MODIFIED));
        t.created_ats
            .push(metadata.get(&file_system::CREATED).map(str::to_string));
        t.modified_ats
            .push(metadata.get(&file_system::MODIFIED).map(str::to_string));
        let mut start = vec![0u8; 32];
        let n = tis.read(&mut start)?;
        start.truncate(n);
        t.last_seen_start = start;
        Ok(())
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.pkg.AbstractPkgTest$EmbeddedTrackingParser"
    }
}

/// `AbstractPkgTest.resourceTypes(list)`.
pub fn resource_types(list: &[Metadata]) -> BTreeMap<String, String> {
    list[1..]
        .iter()
        .map(|m| {
            (
                m.get(&tcp::RESOURCE_NAME_KEY).unwrap_or("null").to_string(),
                m.get(&tcp::EMBEDDED_RESOURCE_TYPE)
                    .unwrap_or("null")
                    .to_string(),
            )
        })
        .collect()
}

/// The ASCII archives the Java tests write with Commons Compress's output
/// streams (not ported): `(name, data)` entries.
pub mod archives {
    /// `(name, data)` entries.
    pub type Entries<'a> = [(&'a str, &'a [u8])];

    /// `TarArchiveOutputStream` (POSIX ustar headers, mode 0644, mtime
    /// now, two zero blocks, padded to a 10240-byte record).
    pub fn tar(entries: &Entries<'_>) -> Vec<u8> {
        let mut builder = tar::Builder::new(Vec::new());
        for (name, data) in entries {
            let mut header = tar::Header::new_ustar();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.set_mtime(1_700_000_000);
            header.set_entry_type(tar::EntryType::Regular);
            builder.append_data(&mut header, name, *data).unwrap();
        }
        let mut out = builder.into_inner().unwrap();
        let record = 10240;
        out.resize(out.len().div_ceil(record) * record, 0);
        out
    }

    /// `CpioArchiveOutputStream` (new ASCII format, "070701").
    pub fn cpio(entries: &Entries<'_>) -> Vec<u8> {
        let mut out = Vec::new();
        let mut ino = 1;
        let mut put = |out: &mut Vec<u8>, name: &str, mode: u32, data: &[u8]| {
            let header = format!(
                "070701{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}",
                if name == "TRAILER!!!" { 0 } else { ino },
                mode,
                0,
                0,
                1,
                1_700_000_000u32,
                data.len(),
                0,
                0,
                0,
                0,
                name.len() + 1,
                0
            );
            ino += 1;
            out.extend_from_slice(header.as_bytes());
            out.extend_from_slice(name.as_bytes());
            out.push(0);
            out.resize(out.len().div_ceil(4) * 4, 0);
            out.extend_from_slice(data);
            out.resize(out.len().div_ceil(4) * 4, 0);
        };
        for (name, data) in entries {
            put(&mut out, name, 0o100644, data);
        }
        put(&mut out, "TRAILER!!!", 0, &[]);
        // padded to the 512-byte block
        out.resize(out.len().div_ceil(512) * 512, 0);
        out
    }

    /// `ArArchiveOutputStream` (BSD-less, names up to 16 characters).
    pub fn ar(entries: &Entries<'_>) -> Vec<u8> {
        let mut out = b"!<arch>\n".to_vec();
        for (name, data) in entries {
            let header = format!(
                "{:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n",
                name,
                1_700_000_000u32,
                0,
                0,
                "100644",
                data.len()
            );
            assert_eq!(60, header.len());
            out.extend_from_slice(header.as_bytes());
            out.extend_from_slice(data);
            if data.len() % 2 != 0 {
                out.push(b'\n');
            }
        }
        out
    }
}
