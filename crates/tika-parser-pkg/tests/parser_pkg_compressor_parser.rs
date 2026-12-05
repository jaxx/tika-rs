// SPDX-License-Identifier: Apache-2.0

//! Java: `org.apache.tika.parser.pkg.CompressorParserTest`.

mod common;

use tika_commons_compress::compressors::{CompressorStreamFactory, names};
use tika_core::error::TikaError;
use tika_core::metadata::{Metadata, tika_core_properties as tcp};
use tika_core::mime::{MediaType, OCTET_STREAM};
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{ContentHandler, SaxResult};
use tika_parser_pkg::CompressorParser;
use tika_parser_zip_commons::detect::CompressorConstants;

/// `NOT_COVERED`: compressed stream types that can't be detected; and
/// zstd, which tika-app ships without (no zstd-jni).
fn not_covered() -> Vec<MediaType> {
    [
        names::LZ4_BLOCK,
        names::SNAPPY_RAW,
        names::DEFLATE64,
        names::ZSTANDARD,
    ]
    .into_iter()
    .map(CompressorConstants::get_media_type)
    .collect()
}

// Java: CompressorParserTest#testCoverage
#[test]
fn test_coverage() {
    let compressor_parser = CompressorParser::default();
    let parse_context = ParseContext::new();
    let _ = CompressorStreamFactory::new(true, 1000);
    for name in CompressorStreamFactory::get_input_stream_compressor_names() {
        let mt = CompressorConstants::get_media_type(name);
        if not_covered().contains(&mt) {
            continue;
        }
        assert_ne!(*OCTET_STREAM, mt, "getting octet-stream for: {name}");
        assert!(
            compressor_parser
                .get_supported_types(&parse_context)
                .contains(&mt),
            "CompressorParser should support: {mt}"
        );
    }
}

// Java: CompressorParserTest#testPack200
#[test]
#[ignore = "pack200 is not ported (Commons Compress's Pack200 unpacker)"]
fn test_pack200() {
    let metadata_list = common::get_recursive_metadata("testPACK200.pack");
    assert_eq!(
        Some("application/x-java-pack200"),
        metadata_list[0].get(&tika_core::metadata::http_headers::CONTENT_TYPE)
    );
    assert_eq!(None, metadata_list[0].get(&tcp::CONTAINER_EXCEPTION));
    assert!(metadata_list.len() > 1);
}

// Java: CompressorParserTest#testQuineXHTML
#[test]
fn test_quine_xhtml() {
    //https://blog.matthewbarber.io/2019/07/22/how-to-make-compressed-file-quines
    assert_eq!(
        Some("true"),
        common::get_xml("quine.gz")
            .unwrap()
            .metadata
            .get(&tcp::EMBEDDED_DEPTH_LIMIT_REACHED)
    );
}

// Java: CompressorParserTest#testQuineRecursive
#[test]
fn test_quine_recursive() {
    common::get_recursive_metadata("quine.gz");
}

struct ThrowsOnStart;

impl ContentHandler for ThrowsOnStart {
    fn start_document(&mut self) -> SaxResult {
        Err(TikaError::sax("test"))
    }
}

// Java: CompressorParserTest#testCloseShieldReleasedWhenHandlerThrows
#[test]
fn test_close_shield_released_when_handler_throws() {
    //a stuck close shield turns the caller's tis.close() into a no-op and leaks
    //its whole TemporaryResources tree
    let mut tis = common::document_stream("bob.gz");
    let result = CompressorParser::default().parse(
        &mut tis,
        &mut ThrowsOnStart,
        &mut Metadata::new(),
        &mut ParseContext::new(),
    );
    assert!(result.unwrap_err().is_sax_exception());
    assert!(!tis.is_close_shield(), "close shield must be released");
}
