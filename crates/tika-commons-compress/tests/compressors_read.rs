// SPDX-License-Identifier: Apache-2.0

//! The compressor streams through `CompressorStreamFactory`, over the
//! pkg module's test documents.

use std::io::{Cursor, Read};
use std::path::Path;

use tika_commons_compress::compressors::gzip::{
    GzipCompressorInputStream, get_uncompressed_file_name,
};
use tika_commons_compress::compressors::{
    CompressorStreamFactory, MemoryLimitException, detect, names,
};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
}

/// Detects, then reads all of `name` through the factory.
fn decompress(factory: &CompressorStreamFactory, name: &str) -> (String, Vec<u8>) {
    let bytes = fixture(name);
    let kind = detect(&bytes).unwrap();
    let mut cis = factory
        .create_compressor_input_stream(kind, Cursor::new(bytes))
        .unwrap();
    assert_eq!(kind, cis.name());
    let mut out = Vec::new();
    cis.read_to_end(&mut out).unwrap();
    (kind.to_string(), out)
}

#[test]
fn reads_each_format() {
    let factory = CompressorStreamFactory::default();
    let (kind, out) = decompress(&factory, "bob.gz");
    assert_eq!(names::GZIP, kind);
    assert_eq!(b"hello world", out.as_slice());
    let (kind, out) = decompress(&factory, "test-bz2.txt.bz2");
    assert_eq!(names::BZIP2, kind);
    assert!(out.starts_with(b"Hello World"));
    let (kind, out) = decompress(&factory, "testTXT.zlib");
    assert_eq!(names::DEFLATE, kind);
    assert!(!out.is_empty());
    let (kind, out) = decompress(&factory, "testLZ4-framed.lz4");
    assert_eq!(names::LZ4_FRAMED, kind);
    assert!(!out.is_empty());
}

#[test]
fn brotli_is_read_by_name() {
    // brotli has no signature: only a name selects it
    let mut cis = CompressorStreamFactory::default()
        .create_compressor_input_stream(
            names::BROTLI,
            Cursor::new(fixture("testBROTLI_compressed.br")),
        )
        .unwrap();
    let mut out = Vec::new();
    cis.read_to_end(&mut out).unwrap();
    assert!(!out.is_empty());
}

#[test]
fn gzip_header_and_concatenation() {
    let bob = GzipCompressorInputStream::new(Cursor::new(fixture("bob.gz")), false).unwrap();
    assert_eq!(Some("alice.txt"), bob.get_meta_data().file_name());
    let read = |concatenated| {
        let mut gz =
            GzipCompressorInputStream::new(Cursor::new(fixture("multiple.gz")), concatenated)
                .unwrap();
        let mut out = Vec::new();
        gz.read_to_end(&mut out).unwrap();
        out
    };
    assert_eq!(b"a".as_slice(), read(false));
    assert_eq!(b"ab".as_slice(), read(true));
    let err = GzipCompressorInputStream::new(Cursor::new(b"not gzip".to_vec()), false)
        .err()
        .unwrap();
    assert_eq!("Input is not in the .gz format.", err.to_string());
}

#[test]
fn gzip_uncompressed_file_name() {
    assert_eq!("a.tar", get_uncompressed_file_name("a.tgz"));
    assert_eq!("a.svg", get_uncompressed_file_name("a.SVGZ"));
    assert_eq!("a", get_uncompressed_file_name("a-gz"));
    assert_eq!("a.txt", get_uncompressed_file_name("a.txt"));
}

#[test]
fn memory_limits() {
    let factory = CompressorStreamFactory::new(false, 100_000);
    for (name, file) in [(names::Z, "testZ_oom.Z"), (names::LZMA, "testLZMA_oom")] {
        let e = factory
            .create_compressor_input_stream(name, Cursor::new(fixture(file)))
            .err()
            .unwrap_or_else(|| panic!("{}", file));
        assert!(e.is_memory_limit(), "{file}");
        assert_eq!("Could not create CompressorInputStream.", e.message());
        assert!(
            MemoryLimitException::is_cause_of(e.cause().unwrap()),
            "{file}"
        );
    }
}

#[test]
fn unported_and_unknown() {
    let factory = CompressorStreamFactory::default();
    for name in [
        names::PACK200,
        names::SNAPPY_RAW,
        names::DEFLATE64,
        names::LZ4_BLOCK,
        names::ZSTANDARD,
    ] {
        let e = factory
            .create_compressor_input_stream(name, Cursor::new(Vec::new()))
            .err()
            .unwrap_or_else(|| panic!("{}", name));
        assert_eq!("Could not create CompressorInputStream.", e.message());
    }
    let e = factory
        .create_compressor_input_stream("nope", Cursor::new(Vec::new()))
        .err()
        .unwrap();
    assert_eq!("Compressor: nope not found.", e.message());
}
