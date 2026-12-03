// SPDX-License-Identifier: Apache-2.0

//! Parity with Java's `SubtitleParser` on random WebVTT and SubRip
//! (`tools/text/SubtitleProbe.java`, `tests/fixtures/java_subtitle_probe.tsv`):
//! the XHTML body, `Content-Type` and `dc:language`.

mod common;

use common::encoding_detector;
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties as tcp};
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{ContentHandler, ToXmlContentHandler};
use tika_parser_text::SubtitleParser;

/// The probe's escaping: `\\`, `\t`, `\n`, `\r`.
fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(o) => out.push(o),
            None => out.push('\\'),
        }
    }
    out
}

#[test]
fn output_matches_java() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/java_subtitle_probe.tsv"
    );
    let probe = std::fs::read_to_string(path).unwrap();
    let parser = SubtitleParser::with_encoding_detector(encoding_detector());
    let mut mismatches = Vec::new();
    let mut total = 0;
    for line in probe.split('\n').filter(|l| !l.is_empty()) {
        let f: Vec<String> = line.split('\t').map(unescape).collect();
        let (kind, input, expected_xml, content_type, language, err) =
            (&f[0], &f[1], &f[2], &f[3], &f[4], &f[5]);
        total += 1;
        let mut metadata = Metadata::new();
        metadata.set(
            &http_headers::CONTENT_TYPE,
            if kind == "vtt" {
                "text/vtt"
            } else {
                "application/x-subrip"
            },
        );
        let mut handler = ToXmlContentHandler::new();
        let result = parser.parse(
            &mut TikaInputStream::from_bytes(input.as_bytes().to_vec()),
            &mut handler,
            &mut metadata,
            &mut ParseContext::new(),
        );
        let xml = handler.as_string();
        let actual_xml = xml.as_str();
        let actual_err = result
            .err()
            .map_or(String::new(), |e| e.java_class_name().to_string());
        let actual_type = metadata.get(&*http_headers::CONTENT_TYPE).unwrap_or("");
        let actual_language = metadata.get(&*tcp::LANGUAGE).unwrap_or("");
        if actual_xml != expected_xml
            || actual_type != content_type
            || actual_language != language
            || &actual_err != err
        {
            mismatches.push(format!(
                "input={input:?}\n java={expected_xml:?} {content_type} {language:?} {err}\n \
                 rust={actual_xml:?} {actual_type} {actual_language:?} {actual_err}"
            ));
        }
    }
    assert_eq!(3000, total);
    assert!(
        mismatches.is_empty(),
        "{} of {total} differ; first:\n{}",
        mismatches.len(),
        mismatches
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
