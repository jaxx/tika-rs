// SPDX-License-Identifier: Apache-2.0

//! `RegexCaptureParserTest`, plus a run checked against Tika 4 in Docker
//! (`fixtures/regex_capture/Rcp.java`): `input.txt` parsed with the
//! patterns of `patterns.tsv` (`capture|match<TAB>key<TAB>pattern`) and
//! `writeContent`, giving `java.txt` (each metadata name in Java's order
//! with its values joined by `|`, then the content).

use indexmap::IndexMap;
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::parser::{ParseContext, Parser, RegexCaptureParser, RegexCaptureParserConfig};
use tika_core::sax::{ContentHandler, DefaultHandler, ToTextContentHandler};

const INPUT: &[u8] = include_bytes!("fixtures/regex_capture/input.txt");
const PATTERNS: &str = include_str!("fixtures/regex_capture/patterns.tsv");
const JAVA: &str = include_str!("fixtures/regex_capture/java.txt");

// Java: RegexCaptureParserTest#testBasic
#[test]
fn test_basic() {
    let mut m = Metadata::new();
    let mut content_handler = DefaultHandler;
    let output = "Something\nTitle: the quick brown fox\nAuthor: jumped over\nCreated: 10/20/2024";
    let mut regexes = IndexMap::new();
    regexes.insert("title".to_string(), "^Title: ([^\r\n]+)".to_string());
    let config = RegexCaptureParserConfig {
        capture_map: regexes,
        ..Default::default()
    };
    let parser = RegexCaptureParser::new(config).unwrap();
    let mut tis = TikaInputStream::from_bytes(output.as_bytes().to_vec());
    parser
        .parse(
            &mut tis,
            &mut content_handler,
            &mut m,
            &mut ParseContext::new(),
        )
        .unwrap();
    assert_eq!(Some("the quick brown fox"), m.get("title"));
}

#[test]
fn metadata_and_content_match_java() {
    let mut config = RegexCaptureParserConfig {
        write_content: true,
        ..Default::default()
    };
    for line in PATTERNS.lines() {
        let f: Vec<&str> = line.splitn(3, '\t').collect();
        let map = if f[0] == "capture" {
            &mut config.capture_map
        } else {
            &mut config.match_map
        };
        map.insert(f[1].to_string(), f[2].to_string());
    }
    let parser = RegexCaptureParser::new(config).unwrap();
    let mut m = Metadata::new();
    let mut handler = ToTextContentHandler::new();
    let mut tis = TikaInputStream::from_bytes(INPUT.to_vec());
    parser
        .parse(&mut tis, &mut handler, &mut m, &mut ParseContext::new())
        .unwrap();

    let mut actual = String::new();
    for name in m.java_names() {
        actual.push_str(&format!("{name}={}\n", m.get_values(name).join("|")));
    }
    actual.push_str(&format!("content={}\n", handler.as_string()));
    assert_eq!(JAVA, actual);
}

#[test]
fn bad_pattern_and_types() {
    let mut config = RegexCaptureParserConfig::default();
    config.match_map.insert("x".to_string(), "(".to_string());
    assert!(RegexCaptureParser::new(config).is_err());
    let parser = RegexCaptureParser::default();
    let types = parser.get_supported_types(&ParseContext::new());
    assert_eq!(
        vec!["text/plain"],
        types.iter().map(|t| t.to_string()).collect::<Vec<_>>()
    );
    assert_eq!(
        "org.apache.tika.parser.RegexCaptureParser",
        parser.class_name()
    );
}
