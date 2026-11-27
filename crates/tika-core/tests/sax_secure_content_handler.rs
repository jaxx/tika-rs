// SPDX-License-Identifier: Apache-2.0

//! Port of `SecureContentHandlerTest`.

use std::io::{self, Read};

use tika_core::error::TikaError;
use tika_core::io::{TemporaryResources, TikaInputStream};
use tika_core::java::io::InputStream;
use tika_core::metadata::{Metadata, http_headers};
use tika_core::sax::{Attributes, ContentHandler, DefaultHandler, SecureContentHandler};

const MANY_BYTES: usize = 2_000_000;

/// commons-io `NullInputStream(size)`: `size` zero bytes, length unknown.
struct NullInputStream(usize);

impl Read for NullInputStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = buf.len().min(self.0);
        buf[..n].fill(0);
        self.0 -= n;
        Ok(n)
    }
}

impl InputStream for NullInputStream {}

fn stream() -> TikaInputStream {
    TikaInputStream::from_stream(NullInputStream(MANY_BYTES), None, None)
}

fn chars(n: usize) -> String {
    "\0".repeat(n)
}

// Java: SecureContentHandlerTest#testZeroCharactersPerByte
#[test]
fn test_zero_characters_per_byte() {
    let mut stream = stream();
    let mut handler = SecureContentHandler::new(DefaultHandler, &stream);
    for _ in 0..MANY_BYTES {
        stream.read_byte().unwrap();
    }
    handler.characters("x").expect("Unexpected SAXException");
}

// Java: SecureContentHandlerTest#testOneCharacterPerByte
#[test]
fn test_one_character_per_byte() {
    let mut stream = stream();
    let mut handler = SecureContentHandler::new(DefaultHandler, &stream);
    let ch = chars(1);
    for _ in 0..MANY_BYTES {
        stream.read_byte().unwrap();
        handler.characters(&ch).expect("Unexpected SAXException");
    }
}

// Java: SecureContentHandlerTest#testTenCharactersPerByte
#[test]
fn test_ten_characters_per_byte() {
    let mut stream = stream();
    let mut handler = SecureContentHandler::new(DefaultHandler, &stream);
    let ch = chars(10);
    for _ in 0..MANY_BYTES {
        stream.read_byte().unwrap();
        handler.characters(&ch).expect("Unexpected SAXException");
    }
}

fn floods(stream: &mut TikaInputStream) -> bool {
    let mut handler = SecureContentHandler::new(DefaultHandler, stream);
    let ch = chars(2000);
    for _ in 0..MANY_BYTES {
        stream.read_byte().unwrap();
        if handler.characters(&ch).is_err() {
            return true;
        }
    }
    false
}

// Java: SecureContentHandlerTest#testManyCharactersPerByte
#[test]
fn test_many_characters_per_byte() {
    assert!(floods(&mut stream()), "Expected SAXException not thrown");
}

// Java: SecureContentHandlerTest#testDeclaredLengthDoesNotInflateByteCount
#[test]
fn test_declared_length_does_not_inflate_byte_count() {
    let mut metadata = Metadata::new();
    // a plausible lie: large enough that no ratio trips, small enough that
    // byteCount * ratio does not overflow and trip for the wrong reason
    metadata.set(
        &http_headers::CONTENT_LENGTH,
        (100i64 * 1024 * 1024 * 1024).to_string().as_str(),
    );
    let mut lying = TikaInputStream::from_stream(
        NullInputStream(MANY_BYTES),
        Some(TemporaryResources::new()),
        Some(&metadata),
    );
    assert!(floods(&mut lying), "Expected SAXException not thrown");
}

// Java: SecureContentHandlerTest#testSomeCharactersWithoutInput
#[test]
fn test_some_characters_without_input() {
    let stream = stream();
    let mut handler = SecureContentHandler::new(DefaultHandler, &stream);
    let ch = chars(100);
    for _ in 0..100 {
        handler.characters(&ch).expect("Unexpected SAXException");
    }
}

// Java: SecureContentHandlerTest#testManyCharactersWithoutInput
#[test]
fn test_many_characters_without_input() {
    let stream = stream();
    let mut handler = SecureContentHandler::new(DefaultHandler, &stream);
    let ch = chars(100);
    let failed = (0..20000).any(|_| handler.characters(&ch).is_err());
    assert!(failed, "Expected SAXException not thrown");
}

fn assert_zip_bomb(handler: &SecureContentHandler<'_>, e: TikaError) {
    assert!(matches!(e, TikaError::SecureSax { .. }), "{e:?}");
    let tika = handler.throw_if_cause_of(e).unwrap_err();
    assert!(matches!(tika, TikaError::Tika { .. }));
    assert_eq!("Zip bomb detected!", tika.to_string());
}

// Java: SecureContentHandlerTest#testNestedElements
#[test]
fn test_nested_elements() {
    let stream = stream();
    let mut handler = SecureContentHandler::new(DefaultHandler, &stream);
    for _ in 1..handler.get_maximum_depth() {
        handler
            .start_element("", "x", "x", &Attributes::new())
            .unwrap();
    }
    let e = handler
        .start_element("", "x", "x", &Attributes::new())
        .expect_err("Nested XML element limit exceeded");
    assert_eq!(
        "Suspected zip bomb: 100 levels of XML element nesting",
        e.to_string()
    );
    assert_zip_bomb(&handler, e);
}

// Java: SecureContentHandlerTest#testNestedEntries
#[test]
fn test_nested_entries() {
    let stream = stream();
    let mut handler = SecureContentHandler::new(DefaultHandler, &stream);
    let mut atts = Attributes::new();
    atts.add_attribute("", "class", "class", "CDATA", "package-entry");
    for _ in 1..=handler.get_maximum_package_entry_depth() {
        handler.start_element("", "div", "div", &atts).unwrap();
    }
    let e = handler
        .start_element("", "div", "div", &atts)
        .expect_err("Nested XML element limit exceeded");
    assert_eq!(
        "Suspected zip bomb: 21 levels of package entry nesting",
        e.to_string()
    );
    assert_zip_bomb(&handler, e);
}

#[test]
fn ratio_message_and_other_handlers_errors() {
    let tis = TikaInputStream::from_bytes(vec![0u8; 10]);
    let mut handler = SecureContentHandler::new(DefaultHandler, &tis);
    handler.set_output_threshold(5);
    handler.set_maximum_compression_ratio(1);
    // a measured length is the denominator, even before any read
    handler.characters("0123456789").unwrap();
    let e = handler.characters("x").unwrap_err();
    assert_eq!(
        "Suspected zip bomb: 10 input bytes produced 11 output characters",
        e.to_string()
    );
    // another handler's error is not this one's
    let other = SecureContentHandler::new(DefaultHandler, &tis);
    assert!(other.throw_if_cause_of(e).is_ok());
    // closing elements pops the package-entry depth
    let mut h = SecureContentHandler::new(DefaultHandler, &tis);
    let mut atts = Attributes::new();
    atts.add_attribute("", "class", "class", "CDATA", "package-entry");
    for _ in 0..100 {
        h.start_element("", "div", "div", &atts).unwrap();
        h.end_element("", "div", "div").unwrap();
    }
}
