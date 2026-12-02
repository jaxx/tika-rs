// SPDX-License-Identifier: Apache-2.0

//! Parity with Java on random inputs (`tools/text/CommonsCsvProbe.java`,
//! `tests/fixtures/java_csv_probe.tsv`): every `CSVSniffer` result and
//! confidence, and `TextAndCSVParser`'s metadata and XHTML body.

mod common;

use common::encoding_detector;
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, http_headers};
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{ContentHandler, ToXmlContentHandler};
use tika_parser_text::TextAndCSVParser;
use tika_parser_text::csv::{CSVSniffer, DELIMITER_PROPERTY, NUM_COLUMNS, NUM_ROWS};

fn probe(kind: &str) -> Vec<Vec<String>> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/java_csv_probe.tsv"
    );
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|l| l.split('\t').next() == Some(kind))
        .map(|l| l.split('\t').skip(1).map(unescape).collect())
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
fn sniffer_matches_java() {
    let rows = probe("sniff");
    assert_eq!(3000, rows.len());
    for row in rows {
        let (input, mark_limit, expected) = (&row[0], row[1].parse::<i32>().unwrap(), &row[2]);
        let sniffer = CSVSniffer::with_limits(mark_limit, vec![',', ';', '\t', '|'], 0.5);
        let mut window: Vec<u16> = input.encode_utf16().collect();
        window.truncate(mark_limit as usize);
        let actual: Vec<String> = sniffer
            .sniff(&window)
            .iter()
            .map(|r| {
                format!(
                    "{}={}",
                    r.get_delimiter().unwrap() as u32,
                    r.get_confidence().to_bits() as i64
                )
            })
            .collect();
        assert_eq!(
            expected,
            &actual.join(" "),
            "{input:?} (mark limit {mark_limit})"
        );
    }
}

#[test]
fn parser_matches_java() {
    let rows = probe("parse");
    assert_eq!(1500, rows.len());
    let parser = TextAndCSVParser::with_encoding_detector(encoding_detector());
    let mut tables = 0;
    for row in rows {
        let input = &row[0];
        let mut metadata = Metadata::new();
        let mut handler = ToXmlContentHandler::new();
        let result = parser.parse(
            &mut TikaInputStream::from_bytes(input.as_bytes().to_vec()),
            &mut handler,
            &mut metadata,
            &mut ParseContext::new(),
        );
        let xml = handler.as_string();
        let body = xml.find("<body>").map_or("", |i| &xml[i..]);
        let get = |v: Option<&str>| v.unwrap_or("null").to_string();
        let actual = [
            get(metadata.get(&*http_headers::CONTENT_TYPE)),
            get(metadata.get(&*DELIMITER_PROPERTY)),
            get(metadata.get(&*NUM_COLUMNS)),
            get(metadata.get(&*NUM_ROWS)),
            body.to_string(),
            result
                .err()
                .map_or(String::new(), |e| e.java_class_name().to_string()),
        ];
        assert_eq!(&row[1..], &actual[..], "{input:?}");
        if row[2] != "null" {
            tables += 1;
        }
    }
    assert!(tables > 150, "{tables} tables");
}
