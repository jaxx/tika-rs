// SPDX-License-Identifier: Apache-2.0

//! Ports of `OfflineContentHandlerTest` and `OfflineEntityResolverTest`.

use tika_core::parser::ParseContext;
use tika_core::sax::{
    DefaultHandler, EntityResolver, OfflineContentHandler, OfflineEntityResolver,
};
use tika_core::utils::xml_reader_utils;

fn parse_offline(xml: &str) {
    let mut offline = OfflineContentHandler::new(DefaultHandler);
    let (handler, resolver) = offline.parts();
    // no network here: a resolver that let the parser open the system id
    // would not get past an empty answer anyway, so check the parse succeeds
    xml_reader_utils::parse_sax_bytes(xml.as_bytes(), handler, resolver).unwrap();
}

// Java: OfflineContentHandlerTest#testExternalDTD
#[test]
fn test_external_dtd() {
    parse_offline("<!DOCTYPE foo SYSTEM \"http://127.234.172.38:7845/bar\"><foo/>");
}

// Java: OfflineContentHandlerTest#testExternalEntity
#[test]
fn test_external_entity() {
    parse_offline(
        "<!DOCTYPE foo [ <!ENTITY bar SYSTEM \"http://127.234.172.38:7845/bar\"> ]><foo>&bar;</foo>",
    );
}

const IDS: &[(Option<&str>, Option<&str>)] = &[
    (None, None),
    (Some("-//W3C//DTD XHTML 1.0//EN"), None),
    (None, Some("http://127.0.0.1:9/x.dtd")),
    (None, Some("file:///etc/passwd")),
    (None, Some("relative.dtd")),
    (None, Some("")),
    (Some("-//X//Y//EN"), Some("https://example.invalid/y.dtd")),
];

// Java: OfflineEntityResolverTest#testInstalledResolversAlwaysAnswerWithAnEmptyStream
// (`XMLReaderUtils.getXMLReader().getEntityResolver()` is `parse_sax`'s
// `OfflineEntityResolver::new(context)`, covered by the first two)
#[test]
fn test_installed_resolvers_always_answer_with_an_empty_stream() {
    let context = ParseContext::new();
    let mut resolvers: Vec<(&str, Box<dyn EntityResolver>)> = vec![
        (
            "OfflineEntityResolver(null)",
            Box::new(OfflineEntityResolver::new(None)),
        ),
        (
            "OfflineEntityResolver(context)",
            Box::new(OfflineEntityResolver::new(Some(&context))),
        ),
        (
            "OfflineContentHandler",
            Box::new(OfflineContentHandler::new(DefaultHandler)),
        ),
        (
            "OfflineContentHandler(context)",
            Box::new(OfflineContentHandler::with_context(
                DefaultHandler,
                Some(&context),
            )),
        ),
    ];
    for (name, resolver) in &mut resolvers {
        for &(public_id, system_id) in IDS {
            let label = format!("{name} for {public_id:?}, {system_id:?}");
            let source = resolver.resolve_entity(public_id, system_id);
            let stream = source.unwrap_or_else(|| panic!("{label} returned null"));
            assert!(stream.is_empty(), "{label} stream is not empty");
        }
    }
}

// Java: OfflineEntityResolverTest#testEmptyStreamTwiceOverIsStillEmpty
#[test]
fn test_empty_stream_twice_over_is_still_empty() {
    use std::io::Read;
    let source = OfflineEntityResolver::new(None)
        .resolve_entity(None, Some("x.dtd"))
        .unwrap();
    let mut stream = source.as_slice();
    let mut one = [0u8; 1];
    assert_eq!(0, stream.read(&mut one).unwrap());
    assert_eq!(0, stream.read(&mut [0u8; 16]).unwrap());
}
