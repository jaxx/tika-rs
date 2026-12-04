// SPDX-License-Identifier: Apache-2.0

//! Port of `UpstreamTestPagesTest.java`: runs Mozilla's own conformance
//! suite (`test/test-pages` at the commit Tika pins) against the port.
//! Comparison mirrors upstream's test-readability.js: in-order DOM walk
//! ignoring whitespace-only text, whitespace-collapsed text, and metadata.
//! Attribute values are compared too, which upstream's harness does not do.
//! Pages in `fixtures/known-failures.txt` must fail; one that passes must
//! be removed from the list.
//!
//! The pages are not committed: `tools/readability/fetch-test-pages.sh`
//! puts them under `target/`, or `TIKA_READABILITY_TEST_PAGES` names the
//! directory. Without them the test passes with a note (Java fails).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;
use tika_jsoup::{self as jsoup, Document, NodeId, NodeKind};
use tika_readability::{Readability, ReadabilityOptions, is_probably_readerable};

const URI: &str = "http://fakehost/test/page.html";
const SHA: &str = "ab4027a8b37669745016869a37a504727992b2ba";

/// JS `\s`.
const WS_CHARS: &str = "\\t\\n\\x0B\\x0C\\r \\x{A0}\\x{1680}\\x{2000}-\\x{200A}\\x{2028}\\x{2029}\\x{202F}\\x{205F}\\x{3000}\\x{FEFF}";
static WS: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("[{WS_CHARS}]+")).unwrap());
static XML_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("^[A-Za-z_:][A-Za-z0-9_:.\\-\u{B7}\u{C0}-\u{FFFD}]*\\z").unwrap());

fn is_ws(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

fn trim(s: &str) -> &str {
    s.trim_matches(is_ws)
}

fn pages_dir() -> Option<PathBuf> {
    let dir = match std::env::var_os("TIKA_READABILITY_TEST_PAGES") {
        Some(d) => PathBuf::from(d),
        None => Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/readability-upstream")
            .join(format!("readability-{SHA}/test/test-pages")),
    };
    dir.is_dir().then_some(dir)
}

fn known_failures() -> BTreeSet<String> {
    let text = include_str!("fixtures/known-failures.txt");
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.split_whitespace().next().unwrap().to_string())
        .collect()
}

fn read(p: &Path) -> String {
    trim(&fs::read_to_string(p).unwrap()).to_string()
}

fn parse_source(html: &str) -> Document {
    let mut doc = jsoup::parse_with_base(html, URI);
    remove_comments(&mut doc, Document::ROOT);
    doc
}

fn remove_comments(doc: &mut Document, node: NodeId) {
    for child in doc.children(node).to_vec() {
        if matches!(doc.node(child).kind, NodeKind::Comment(_)) {
            doc.remove(child);
        } else {
            remove_comments(doc, child);
        }
    }
}

fn check(dir: &Path) -> Vec<String> {
    let mut problems = Vec::new();
    let source = read(&dir.join("source.html"));
    let expected_html = read(&dir.join("expected.html"));
    let expected_meta: Value =
        serde_json::from_str(&read(&dir.join("expected-metadata.json"))).unwrap();

    let mut doc = parse_source(&source);
    let options = ReadabilityOptions::new().classes_to_preserve(&["caption"]);
    let article = match Readability::with_options(&mut doc, &options).parse() {
        Ok(Some(a)) => a,
        Ok(None) => {
            problems.push("no article".to_string());
            return problems;
        }
        Err(e) => {
            problems.push(format!("threw {e}"));
            return problems;
        }
    };

    let actual = jsoup::parse_with_base(&article.content_html(), "");
    let expected = jsoup::parse_with_base(&expected_html, "");
    if let Some(p) = compare_dom(&actual, &expected) {
        problems.push(format!("content: {p}"));
    }
    let meta = |k: &str| expected_meta.get(k);
    compare_meta(&mut problems, "title", meta("title"), article.title(), true);
    compare_meta(
        &mut problems,
        "byline",
        meta("byline"),
        article.byline(),
        true,
    );
    compare_meta(
        &mut problems,
        "excerpt",
        meta("excerpt"),
        article.excerpt(),
        true,
    );
    compare_meta(
        &mut problems,
        "siteName",
        meta("siteName"),
        article.site_name(),
        true,
    );
    compare_meta(&mut problems, "dir", meta("dir"), article.dir(), false);
    compare_meta(&mut problems, "lang", meta("lang"), article.lang(), false);
    compare_meta(
        &mut problems,
        "publishedTime",
        meta("publishedTime"),
        article.published_time(),
        false,
    );

    if let Some(Value::Bool(readerable)) = meta("readerable")
        && is_probably_readerable(&parse_source(&source)) != *readerable
    {
        problems.push(format!("readerable: expected {readerable}"));
    }
    problems
}

/// Upstream checks dir, lang and publishedTime only when the expectation is
/// truthy.
fn compare_meta(
    problems: &mut Vec<String>,
    key: &str,
    expected: Option<&Value>,
    actual: Option<&str>,
    always: bool,
) {
    let exp = expected.and_then(Value::as_str);
    if !always && exp.is_none_or(str::is_empty) {
        return;
    }
    if exp != actual {
        problems.push(format!("{key}: expected <{exp:?}> got <{actual:?}>"));
    }
}

fn next(doc: &Document, n: NodeId) -> Option<NodeId> {
    if let Some(c) = doc.first_child(n) {
        return Some(c);
    }
    let mut n = Some(n);
    while let Some(x) = n
        && doc.next_sibling(x).is_none()
    {
        n = doc.parent(x);
    }
    n.and_then(|x| doc.next_sibling(x))
}

fn next_ignoring_empty_text(doc: &Document, n: NodeId) -> Option<NodeId> {
    let mut n = Some(n);
    loop {
        n = n.and_then(|x| next(doc, x));
        match n {
            Some(x) if doc.text(x).is_some_and(|t| trim(t).is_empty()) => continue,
            _ => return n,
        }
    }
}

fn node_str(doc: &Document, n: Option<NodeId>) -> String {
    let Some(n) = n else {
        return "(no node)".into();
    };
    if let Some(t) = doc.text(n) {
        return format!("#text({})", collapse(t));
    }
    let Some(name) = doc.element_name(n) else {
        return format!("some other node type: {}", doc.node_name(n));
    };
    let mut rv = name.to_string();
    if !doc.attr(n, "id").is_empty() {
        rv += &format!("#{}", doc.attr(n, "id"));
    }
    if !doc.attr(n, "class").is_empty() {
        rv += &format!(".({})", doc.attr(n, "class"));
    }
    rv
}

/// We don't pretty-print both sides as upstream does, so edges of text
/// runs are trimmed too.
fn collapse(s: &str) -> String {
    trim(&WS.replace_all(s, " ")).to_string()
}

fn compare_dom(actual: &Document, expected: &Document) -> Option<String> {
    let mut a = actual.first_element_child(Document::ROOT);
    let mut e = expected.first_element_child(Document::ROOT);
    while a.is_some() || e.is_some() {
        let as_ = node_str(actual, a);
        let es = node_str(expected, e);
        if as_ != es {
            return Some(format!(
                "expected {} got {}{}",
                truncate(&es),
                truncate(&as_),
                context(actual, a)
            ));
        }
        // stricter than upstream, whose value check reads an undefined name
        // and so compares counts only
        if let (Some(an), Some(en)) = (a, e)
            && actual.is_element(an)
        {
            let av = attribute_values(actual, an);
            let ev = attribute_values(expected, en);
            if av != ev {
                return Some(format!("attributes of {as_}: expected {ev:?} got {av:?}"));
            }
        }
        a = a.and_then(|x| next_ignoring_empty_text(actual, x));
        e = e.and_then(|x| next_ignoring_empty_text(expected, x));
    }
    None
}

fn attribute_values(doc: &Document, e: NodeId) -> BTreeMap<String, String> {
    doc.element_attrs(e)
        .iter()
        .filter(|(k, _)| XML_NAME.is_match(k))
        // expected files spell boolean attributes both itemscope="" and
        // itemscope="itemscope"
        .map(|(k, v)| (k.clone(), if v == k { String::new() } else { v.clone() }))
        .collect()
}

fn context(doc: &Document, n: Option<NodeId>) -> String {
    match n.and_then(|x| doc.parent(x)) {
        Some(p) => format!(" (in {})", truncate(&doc.outer_html(p))),
        None => String::new(),
    }
}

fn truncate(s: &str) -> String {
    if s.encode_utf16().count() > 200 {
        format!("{}...", s.chars().take(200).collect::<String>())
    } else {
        s.to_string()
    }
}

// Java: UpstreamTestPagesTest#testPages
#[test]
fn test_pages() {
    let Some(root) = pages_dir() else {
        eprintln!(
            "upstream test pages not found; run tools/readability/fetch-test-pages.sh \
             (or set TIKA_READABILITY_TEST_PAGES)"
        );
        return;
    };
    let known = known_failures();
    let mut dirs: Vec<PathBuf> = fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    assert!(
        dirs.len() > 100,
        "expected the upstream suite under {}",
        root.display()
    );

    let mut failures = Vec::new();
    let mut pass = 0;
    for dir in &dirs {
        let name = dir.file_name().unwrap().to_string_lossy().to_string();
        let problems = check(dir);
        if problems.is_empty() {
            pass += 1;
        }
        let is_known = known.contains(&name);
        if problems.is_empty() && is_known {
            failures.push(format!(
                "{name} now passes: remove it from known-failures.txt"
            ));
        }
        if !problems.is_empty() && !is_known {
            failures.push(format!("{name}: {}", problems.join("\n  ")));
        }
    }
    eprintln!("pass {pass} / {}", dirs.len());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
