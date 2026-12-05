// SPDX-License-Identifier: Apache-2.0

//! Parity with the JDK 21 SAX parser as Tika configures it
//! (`tools/xml/SaxEventsProbe.java`, `tests/fixtures/java_sax_events.tsv`):
//! the events, entity resolutions and fatal errors for hand-written edge
//! cases, encodings, the xml module's test documents and 2000 random
//! documents. Adjacent `characters` (and `ignorableWhitespace`) calls are
//! joined on both sides: where Xerces splits text is not observable to
//! Tika's handlers.

use std::sync::OnceLock;

use tika_core::error::TikaError;
use tika_core::java::xml::sax_parser;
use tika_core::sax::{Attributes, ContentHandler, EntityResolver, SaxResult};

/// Documents whose events differ (see `porting-status.md`), by name.
const KNOWN: &[(&str, &str)] = &[
    (
        "badutf8-3",
        "a sequence cut off by the end of a tiny input fails in Xerces' first \
         buffer load, before startDocument",
    ),
    (
        "random1575",
        "after a supplementary-plane character reference Xerces reads the \
         following text in other chunks, so a later `]]>` loses less of it",
    ),
    (
        "utf16le-decl8",
        "UTF-16 bytes declaring UTF-8: Xerces switches readers mid-stream; \
         the text stays UTF-16 here",
    ),
];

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

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

#[derive(Default)]
struct Recorder {
    events: Vec<String>,
    text: String,
    text_kind: char,
}

impl Recorder {
    fn flush(&mut self) {
        if !self.text.is_empty() {
            self.events.push(format!(
                "{} {}",
                self.text_kind,
                std::mem::take(&mut self.text)
            ));
        }
        self.text_kind = '\0';
    }

    fn text(&mut self, kind: char, ch: &str) {
        if self.text_kind != kind {
            self.flush();
            self.text_kind = kind;
        }
        self.text.push_str(ch);
    }

    fn add(&mut self, e: String) {
        self.flush();
        self.events.push(e);
    }
}

impl EntityResolver for Recorder {
    fn resolve_entity(
        &mut self,
        public_id: Option<&str>,
        system_id: Option<&str>,
    ) -> Option<Vec<u8>> {
        self.add(format!(
            "R {} {}",
            public_id.unwrap_or("null"),
            system_id.unwrap_or("null")
        ));
        Some(Vec::new())
    }
}

impl ContentHandler for Recorder {
    fn start_document(&mut self) -> SaxResult {
        self.add("SD".into());
        Ok(())
    }
    fn end_document(&mut self) -> SaxResult {
        self.add("ED".into());
        Ok(())
    }
    fn start_prefix_mapping(&mut self, prefix: &str, uri: &str) -> SaxResult {
        self.add(format!("M {prefix} {uri}"));
        Ok(())
    }
    fn end_prefix_mapping(&mut self, prefix: &str) -> SaxResult {
        self.add(format!("N {prefix}"));
        Ok(())
    }
    fn start_element(&mut self, uri: &str, local: &str, q: &str, atts: &Attributes) -> SaxResult {
        self.add(format!("S {{{uri}}}{local} {q}"));
        for i in 0..atts.get_length() {
            self.add(format!(
                "A {{{}}}{} {} {}={}",
                atts.get_uri(i).unwrap(),
                atts.get_local_name(i).unwrap(),
                atts.get_q_name(i).unwrap(),
                atts.get_type(i).unwrap(),
                atts.get_value(i).unwrap()
            ));
        }
        Ok(())
    }
    fn end_element(&mut self, uri: &str, local: &str, q: &str) -> SaxResult {
        self.add(format!("E {{{uri}}}{local} {q}"));
        Ok(())
    }
    fn characters(&mut self, ch: &str) -> SaxResult {
        self.text('C', ch);
        Ok(())
    }
    fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
        self.text('W', ch);
        Ok(())
    }
    fn processing_instruction(&mut self, target: &str, data: &str) -> SaxResult {
        self.add(format!("P {target} {data}"));
        Ok(())
    }
    fn skipped_entity(&mut self, name: &str) -> SaxResult {
        self.add(format!("K {name}"));
        Ok(())
    }
}

/// Routes resolutions into the same event list.
struct Both(Recorder);

fn run(input: &[u8]) -> String {
    let mut r = Both(Recorder::default());
    // the recorder is both handler and resolver: split it through a cell
    let cell = std::cell::RefCell::new(&mut r.0);
    struct H<'a, 'b>(&'a std::cell::RefCell<&'b mut Recorder>);
    impl ContentHandler for H<'_, '_> {
        fn start_document(&mut self) -> SaxResult {
            self.0.borrow_mut().start_document()
        }
        fn end_document(&mut self) -> SaxResult {
            self.0.borrow_mut().end_document()
        }
        fn start_prefix_mapping(&mut self, p: &str, u: &str) -> SaxResult {
            self.0.borrow_mut().start_prefix_mapping(p, u)
        }
        fn end_prefix_mapping(&mut self, p: &str) -> SaxResult {
            self.0.borrow_mut().end_prefix_mapping(p)
        }
        fn start_element(&mut self, u: &str, l: &str, q: &str, a: &Attributes) -> SaxResult {
            self.0.borrow_mut().start_element(u, l, q, a)
        }
        fn end_element(&mut self, u: &str, l: &str, q: &str) -> SaxResult {
            self.0.borrow_mut().end_element(u, l, q)
        }
        fn characters(&mut self, ch: &str) -> SaxResult {
            self.0.borrow_mut().characters(ch)
        }
        fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
            self.0.borrow_mut().ignorable_whitespace(ch)
        }
        fn processing_instruction(&mut self, t: &str, d: &str) -> SaxResult {
            self.0.borrow_mut().processing_instruction(t, d)
        }
        fn skipped_entity(&mut self, n: &str) -> SaxResult {
            self.0.borrow_mut().skipped_entity(n)
        }
    }
    impl EntityResolver for H<'_, '_> {
        fn resolve_entity(&mut self, p: Option<&str>, s: Option<&str>) -> Option<Vec<u8>> {
            self.0.borrow_mut().resolve_entity(p, s)
        }
    }
    let mut handler = H(&cell);
    let mut resolver = H(&cell);
    let result = sax_parser::parse(input, &mut handler, &mut resolver);
    let r = cell.into_inner();
    if let Err(e) = result {
        let line = match &e {
            TikaError::Io(_) => e.java_to_string(),
            _ => e.java_to_string(),
        };
        r.add(format!("X {line}"));
    }
    r.flush();
    r.events.join("\n")
}

fn cases() -> &'static Vec<(String, Vec<u8>, String)> {
    static CASES: OnceLock<Vec<(String, Vec<u8>, String)>> = OnceLock::new();
    CASES.get_or_init(|| {
        let tsv = include_str!("fixtures/java_sax_events.tsv");
        tsv.lines()
            .map(|line| {
                let mut parts = line.splitn(3, '\t');
                let name = parts.next().unwrap().to_string();
                let input = hex(parts.next().unwrap());
                let events = unescape(parts.next().unwrap_or(""));
                (name, input, events)
            })
            .collect()
    })
}

#[test]
fn sax_events_match_the_jdk() {
    let mut mismatches = Vec::new();
    for (name, input, expected) in cases() {
        let actual = run(input);
        if &actual != expected {
            mismatches.push((name.clone(), expected.clone(), actual));
        }
    }
    let unexpected: Vec<_> = mismatches
        .iter()
        .filter(|(n, _, _)| !KNOWN.iter().any(|(k, _)| k == n))
        .collect();
    for (name, expected, actual) in unexpected.iter().take(15) {
        let first = expected
            .lines()
            .zip(actual.lines())
            .position(|(a, b)| a != b)
            .unwrap_or(expected.lines().count().min(actual.lines().count()));
        let ctx = |s: &str| {
            s.lines()
                .skip(first)
                .take(3)
                .collect::<Vec<_>>()
                .join(" | ")
        };
        eprintln!(
            "{name}: line {first}\n  java: {}\n  rust: {}",
            ctx(expected),
            ctx(actual)
        );
    }
    let fixed: Vec<_> = KNOWN
        .iter()
        .filter(|(k, _)| !mismatches.iter().any(|(n, _, _)| n == k))
        .collect();
    assert!(
        unexpected.is_empty() && fixed.is_empty(),
        "{} of {} documents differ unexpectedly; known cases now matching: {fixed:?}",
        unexpected.len(),
        cases().len()
    );
}
