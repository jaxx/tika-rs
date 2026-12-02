// SPDX-License-Identifier: Apache-2.0

//! Parity with Java's `MarkdownParser` (commonmark-java) on random Markdown
//! (`tools/text/MarkdownProbe.java`, `tests/fixtures/java_markdown_probe.tsv`):
//! the XHTML body. The engine here is pulldown-cmark; where the two
//! CommonMark implementations disagree the cases are counted below.

mod common;

use common::encoding_detector;
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{ContentHandler, ToXmlContentHandler};
use tika_parser_text::MarkdownParser;

/// Inputs whose XHTML differs from Java's, all engine differences
/// (`SHOW_MISMATCHES=1` lists them; see `porting-status.md`):
/// - 3: strikethrough — pulldown-cmark opens and closes `~`/`~~` runs that
///   commonmark-java's flanking rules reject (`a~~(x)~~`, `\~~b`, a `~~`
///   closed by a longer run);
/// - 2: a code span across a paragraph continuation line keeps that
///   line's leading spaces or tab (commonmark-java strips them, as the
///   spec does);
/// - 1: a tab on a blank line inside indented code becomes spaces;
/// - 1: commonmark-java accepts a table whose header row has fewer cells
///   than its delimiter row (GFM does not; pulldown-cmark keeps a
///   paragraph).
const ENGINE_MISMATCHES: usize = 7;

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
        "/tests/fixtures/java_markdown_probe.tsv"
    );
    let probe = std::fs::read_to_string(path).unwrap();
    let parser = MarkdownParser::with_encoding_detector(encoding_detector());
    let mut mismatches = Vec::new();
    let mut total = 0;
    for line in probe.lines() {
        let f: Vec<String> = line.split('\t').map(unescape).collect();
        let (input, expected, err) = (&f[0], &f[1], &f[2]);
        total += 1;
        let mut handler = ToXmlContentHandler::new();
        let result = parser.parse(
            &mut TikaInputStream::from_bytes(input.as_bytes().to_vec()),
            &mut handler,
            &mut Metadata::new(),
            &mut ParseContext::new(),
        );
        let xml = handler.as_string();
        let body = xml.find("<body>").map_or("", |i| &xml[i..]);
        let actual_err = result
            .err()
            .map_or(String::new(), |e| e.java_class_name().to_string());
        if body != expected || &actual_err != err {
            mismatches.push(format!(
                "input={input:?}\n java={expected:?}\n rust={body:?}"
            ));
        }
    }
    assert_eq!(3000, total);
    if std::env::var_os("SHOW_MISMATCHES").is_some() {
        for m in &mismatches {
            println!("{m}");
        }
    }
    assert_eq!(
        ENGINE_MISMATCHES,
        mismatches.len(),
        "first:\n{}",
        mismatches
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
