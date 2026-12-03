// SPDX-License-Identifier: Apache-2.0

//! Parity with Java's `Latin1StringsParser` on random bytes
//! (`tools/text/Latin1StringsProbe.java`,
//! `tests/fixtures/java_latin1_strings_probe.tsv`): the XHTML body. Six
//! inputs pass the 64 KiB buffers, with UTF-8 lead bytes and zeros at
//! their edge.

use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{ContentHandler, ToXmlContentHandler};
use tika_parser_text::Latin1StringsParser;

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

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
fn xhtml_matches_java() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/java_latin1_strings_probe.tsv"
    );
    let probe = std::fs::read_to_string(path).unwrap();
    let parser = Latin1StringsParser::new();
    let mut mismatches = Vec::new();
    let mut total = 0;
    for line in probe.split('\n').filter(|l| !l.is_empty()) {
        let (hex, expected) = line.split_once('\t').unwrap();
        let expected = unescape(expected);
        total += 1;
        let mut handler = ToXmlContentHandler::new();
        parser
            .parse(
                &mut TikaInputStream::from_bytes(unhex(hex)),
                &mut handler,
                &mut Metadata::new(),
                &mut ParseContext::new(),
            )
            .unwrap();
        let xml = handler.as_string();
        let body = xml.find("<body").map_or("", |i| &xml[i..]);
        if body != expected {
            let short = |s: &str| s.chars().take(300).collect::<String>();
            mismatches.push(format!(
                "input={}\n java={:?}\n rust={:?}",
                short(hex),
                short(&expected),
                short(body)
            ));
        }
    }
    assert_eq!(3006, total);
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
