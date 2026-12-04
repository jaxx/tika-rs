// SPDX-License-Identifier: Apache-2.0

//! Parity with jsoup 1.24.1's serialization (`outerHtml()`, pretty-printing
//! off) over the events probe's documents (`tools/html/JsoupHtmlProbe.java`,
//! `tests/fixtures/java_jsoup_html.tsv`), parsed with `JSoupParser`'s tag
//! set and with jsoup's defaults.

/// The probe's escaping: `\\`, `\t`, `\n`, `\r`, `\0`.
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
            Some('0') => out.push('\0'),
            Some(o) => out.push(o),
            None => out.push('\\'),
        }
    }
    out
}

/// Name, input, and jsoup's output with each tag set, from both probe
/// files.
fn cases() -> Vec<(String, String, String, String)> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/");
    let events = std::fs::read_to_string(format!("{dir}java_jsoup_events.tsv")).unwrap();
    let html = std::fs::read_to_string(format!("{dir}java_jsoup_html.tsv")).unwrap();
    events
        .split('\n')
        .filter(|l| !l.is_empty())
        .zip(html.split('\n').filter(|l| !l.is_empty()))
        .map(|(e, h)| {
            let e: Vec<&str> = e.split('\t').collect();
            let h: Vec<&str> = h.split('\t').collect();
            assert_eq!(e[0], h[0]);
            (
                e[0].to_string(),
                unescape(e[1]),
                unescape(h[1]),
                unescape(h[2]),
            )
        })
        .collect()
}

fn first_difference(java: &str, rust: &str) -> String {
    let i = java
        .char_indices()
        .zip(rust.chars())
        .find(|((_, x), y)| x != y)
        .map_or(java.len().min(rust.len()), |((i, _), _)| i);
    let from = java[..i].char_indices().rev().nth(60).map_or(0, |(j, _)| j);
    format!(
        "\n  java: {:?}\n  rust: {:?}",
        java[from..].chars().take(140).collect::<String>(),
        rust.get(from..)
            .unwrap_or("")
            .chars()
            .take(140)
            .collect::<String>()
    )
}

/// The counts are over both parses of each document (6054 outputs).
///
/// Documents that differ only where an attribute was written without a
/// value (`<p id>`): jsoup keeps no value and writes the bare name;
/// html5ever's tokens cannot tell it from `id=""`, written with its value.
const VALUELESS: usize = 1799;

/// Documents that differ only in CR LF / CR written as LF in attribute
/// values and comments (as in the events parity test).
const CR_ONLY: usize = 147;

/// Documents with a CDATA section in SVG or MathML: jsoup keeps a
/// `CDataNode` and writes `<![CDATA[...]]>` back; html5ever's tokens give
/// its text, written escaped.
const CDATA: usize = 12;

/// Documents whose tree differs (the events parity test counts those).
const TREE: usize = 90;

/// `java` with each CDATA section written as escaped text.
fn cdata_as_text(java: &str) -> String {
    let mut out = String::new();
    let mut rest = java;
    while let Some(i) = rest.find("<![CDATA[") {
        out.push_str(&rest[..i]);
        let body = &rest[i + 9..];
        let end = body.find("]]>").unwrap_or(body.len());
        out.push_str(
            &body[..end]
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;"),
        );
        rest = body.get(end + 3..).unwrap_or("");
    }
    out.push_str(rest);
    out
}

#[test]
fn outer_html_matches_jsoup() {
    let mut valueless = 0;
    let mut cr_only = 0;
    let mut cdata = 0;
    let mut other = Vec::new();
    let cases = cases();
    for (name, input, java_tika, java_default) in &cases {
        let tika = tika_jsoup::parse(input);
        let default = tika_jsoup::parse_with_base(input, "http://fakehost/test/page.html");
        for (kind, java, rust) in [
            ("tika", java_tika, tika),
            ("default", java_default, default),
        ] {
            let out = rust.outer_html(tika_jsoup::Document::ROOT);
            if &out == java {
                continue;
            }
            let bare = |s: &str| s.replace("=\"\"", "");
            let lf = |s: &str| bare(s).replace("\r\n", "\n").replace('\r', "\n");
            if bare(&out) == bare(java) {
                valueless += 1;
            } else if lf(&out) == lf(java) {
                cr_only += 1;
            } else if lf(&out) == lf(&cdata_as_text(java)) {
                cdata += 1;
            } else {
                other.push(format!("{name} ({kind}): {}", first_difference(java, &out)));
            }
        }
    }
    assert_eq!(3027, cases.len());
    if std::env::var_os("SHOW_MISMATCHES").is_some() {
        for m in &other {
            println!("{m}\n");
        }
    }
    assert_eq!(
        (VALUELESS, CR_ONLY, CDATA, TREE),
        (valueless, cr_only, cdata, other.len()),
        "(valueless-attribute, CR-only, CDATA, other) mismatches; first others:\n{}",
        other
            .iter()
            .take(6)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n\n")
    );
}
