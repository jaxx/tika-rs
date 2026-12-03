// SPDX-License-Identifier: Apache-2.0

//! Port of `Latin1StringsParserTest`.

use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{BodyContentHandler, ContentHandler};
use tika_parser_text::Latin1StringsParser;

fn parse(bytes: Vec<u8>) -> String {
    let mut handler = BodyContentHandler::default();
    Latin1StringsParser::new()
        .parse(
            &mut TikaInputStream::from_bytes(bytes),
            &mut handler,
            &mut Metadata::new(),
            &mut ParseContext::new(),
        )
        .unwrap();
    handler.as_string()
}

// Java: Latin1StringsParserTest#testParse
#[test]
fn test_parse() {
    let test_str = "These are Latin1 accented scripts: \u{C2} \u{C3} \u{C9} \u{DC} \u{E2} \
                    \u{E3} \u{E9} \u{FC}";
    let small_str = "ab";
    let iso8859: Vec<u8> = test_str.chars().map(|c| c as u8).collect();
    let utf8 = test_str.as_bytes();
    // getBytes(UTF_16): big-endian with a BOM
    let mut utf16 = vec![0xFE, 0xFF];
    utf16.extend(test_str.encode_utf16().flat_map(u16::to_be_bytes));
    let zeros = [0u8; 10];
    let trash = [0x00, 0x01, 0x02, 0x03, 0x1E, 0x1F, 0xFF];
    let mut bytes = Vec::new();
    bytes.extend(&iso8859);
    bytes.extend(&zeros);
    bytes.extend(utf8);
    bytes.extend(&trash);
    bytes.extend(&utf16);
    bytes.extend(&zeros);
    bytes.extend(small_str.as_bytes());
    let expected = format!("{test_str}\n{test_str}\n{test_str}\n");
    // the result is the test string 3 times
    assert_eq!(expected, parse(bytes));
}

/// Strings across the 64 KiB buffer and output flushes: the same as one
/// pass would give.
#[test]
fn long_input_spans_buffers() {
    let word = "abcdefghij\u{0}\u{1}";
    let bytes: Vec<u8> = word.repeat(6_000).into_bytes();
    let text = parse(bytes);
    assert_eq!("abcdefghij\n".repeat(6_000), text);
    // one long string: flushed in pieces, written whole
    let long = "x".repeat(70_000);
    assert_eq!(format!("{long}\n"), parse(long.clone().into_bytes()));
}
