// SPDX-License-Identifier: Apache-2.0

//! Port of `DataURISchemeParserTest`.

use std::io::Read;

use tika_core::mime::MediaType;
use tika_parser_datauri_commons::DataURISchemeUtil;

fn util() -> DataURISchemeUtil {
    DataURISchemeUtil::new()
}

// Java: DataURISchemeParserTest#testEmpty
#[test]
fn test_empty() {
    let d = util().parse("data:,").unwrap();
    assert!(!d.is_base64());
    assert_eq!(None, d.get_media_type());
    let mut buf = [0u8; 1];
    assert_eq!(0, d.get_input_stream().read(&mut buf).unwrap());
}

// Java: DataURISchemeParserTest#testNewlines
#[test]
fn test_newlines() {
    let data = "data:image/png;base64,R0lG\nODdh";
    let d = util().parse(data).unwrap();
    assert!(d.is_base64());
    assert_eq!(MediaType::image("png"), d.get_media_type());
    let expected = "data:image/png;base64,R0lGODdh";
    assert_eq!(util().parse(expected).unwrap(), util().parse(data).unwrap());
}

// Java: DataURISchemeParserTest#testBackslashNewlines
#[test]
fn test_backslash_newlines() {
    // as in a css fragment
    let data = "data:image/png;base64,R0lG\\\nODdh";
    let d = util().parse(data).unwrap();
    assert!(d.is_base64());
    assert_eq!(MediaType::image("png"), d.get_media_type());
    let expected = "data:image/png;base64,R0lGODdh";
    assert_eq!(util().parse(expected).unwrap(), util().parse(data).unwrap());
}

// Java: DataURISchemeParserTest#testUTF8
#[test]
fn test_utf8() {
    let utf8 = "\u{0628}\u{0631}\u{0646}\u{0633}\u{062A}\u{0648}\u{0646}";
    let data = format!("data:text/plain;charset=UTF-8;page=21,the%20data:{utf8}");
    let d = util().parse(&data).unwrap();
    let mut bytes = Vec::new();
    d.get_input_stream().read_to_end(&mut bytes).unwrap();
    assert!(String::from_utf8(bytes).unwrap().contains(utf8));
}

#[test]
fn charsets_and_extraction() {
    let d = util()
        .parse("data:text/plain;charset=ISO-8859-1,caf\u{e9}\u{20AC}")
        .unwrap();
    assert_eq!(b"caf\xE9?", d.data());
    let d = util().parse("data:text/plain;charset=UTF-16LE,a").unwrap();
    assert_eq!(b"a\0", d.data());
    // a type that does not parse: Java's NullPointerException
    let e = util().parse("data:,abc").unwrap_err();
    assert_eq!("java.lang.NullPointerException", e.java_class_name());
    let found = util()
        .extract("x = \"data:image/gif;base64,R0lG\"; y = 'data:,'")
        .unwrap();
    assert_eq!(2, found.len());
    assert_eq!(b"GIF".to_vec(), found[0].data());
}
