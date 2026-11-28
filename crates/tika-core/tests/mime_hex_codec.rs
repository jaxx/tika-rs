// SPDX-License-Identifier: Apache-2.0

//! `HexCoDec` (no Java test class).

mod common;

use common::panic_msg;
use tika_core::mime::hex_codec::{
    HexError, decode, decode_chars, decode_range, encode, encode_range,
};

fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

#[test]
fn encodes_lower_case() {
    assert_eq!("", encode(&[]));
    assert_eq!("00017f80ff", encode(&[0x00, 0x01, 0x7f, 0x80, 0xff]));
    assert_eq!("7f80", encode_range(&[0x00, 0x7f, 0x80, 0xff], 1, 2));
    assert!(panic_msg(|| encode_range(&[1, 2], 1, 2)).contains("out of range"));
}

#[test]
fn decodes_either_case() {
    assert_eq!(Ok(vec![]), decode(""));
    assert_eq!(Ok(vec![0x00, 0xab, 0xcd, 0xef, 0xff]), decode("00abCDeFFF"));
    assert_eq!(Ok(vec![0x12, 0x34]), decode_chars(&utf16("1234")));
    assert_eq!(Ok(vec![0x34]), decode_range(&utf16("123456"), 2, 2));
    let bytes: Vec<u8> = (0..=255).collect();
    assert_eq!(Ok(bytes.clone()), decode(&encode(&bytes)));
}

#[test]
fn rejects_bad_input_as_java() {
    // the length is checked before any character
    assert_eq!(Err(HexError::OddLength), decode("zzz"));
    assert_eq!("Length must be even", HexError::OddLength.to_string());
    let e = decode("0g").unwrap_err();
    assert_eq!(HexError::NotAHexChar('g'), e);
    assert_eq!("Not a hex char - 'g'", e.to_string());
    // the high nibble's character is checked first
    assert_eq!(Err(HexError::NotAHexChar('x')), decode("xy"));
    // Java counts UTF-16 units: an emoji is two, so the length is even
    assert_eq!(
        Err(HexError::NotAHexChar(char::REPLACEMENT_CHARACTER)),
        decode("😀")
    );
    assert_eq!(Err(HexError::NotAHexChar('é')), decode("éa"));
    // past the end of the array: Java's ArrayIndexOutOfBoundsException
    assert!(panic_msg(|| decode_range(&utf16("12"), 1, 2)).contains("out of bounds"));
}
