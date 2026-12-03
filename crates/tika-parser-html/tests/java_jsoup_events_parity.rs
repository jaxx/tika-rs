// SPDX-License-Identifier: Apache-2.0

//! Parity with jsoup 1.24.1 as `JSoupParser` runs it
//! (`tools/html/JsoupEventsProbe.java`, `tests/fixtures/java_jsoup_events.tsv`):
//! the events `TikaNodeFilter` sends for the module's fixtures and 3000
//! random tag-soup documents. Adjacent text events are joined on both
//! sides: jsoup's text-node boundaries reach Tika's output only as
//! consecutive `characters` calls.

use tika_parser_html::dom::{self, Document, NodeKind};

/// Documents whose events differ only because html5ever turns CR LF and
/// CR into LF (the spec's input preprocessing; jsoup keeps them) in
/// attribute values and comments: `dom` restores them in text only.
const CR_ONLY: usize = 77;

/// Documents whose events differ otherwise (see `porting-status.md`): 24
/// in where whitespace runs land (jsoup and html5ever split character
/// tokens differently around NUL and at insertion-mode changes), 38 in tree
/// building (attribute case kept when jsoup merges onto `html`/`body`,
/// foreign content in tables, `form`, `select`, `frameset`, `image`).
const OTHER: usize = 62;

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

/// An event: `S name`, `A key=value`, `T text`, `E name`.
type Event = (char, String);

/// The Java stream, its text runs joined.
fn parse_events(s: &str) -> Vec<Event> {
    let mut out: Vec<Event> = Vec::new();
    let mut lines = s.split('\n').peekable();
    while let Some(line) = lines.next() {
        if line.is_empty() && lines.peek().is_none() {
            break;
        }
        let (kind, rest) = line.split_at(1);
        let mut value = rest.strip_prefix(' ').unwrap_or(rest).to_string();
        let kind = kind.chars().next().unwrap();
        // a text value runs on to the next line that starts an event
        if kind == 'T' || kind == 'D' || kind == 'A' {
            while let Some(next) = lines.peek() {
                if is_event_line(next) {
                    break;
                }
                value.push('\n');
                value.push_str(lines.next().unwrap());
            }
        }
        push(&mut out, if kind == 'D' { 'T' } else { kind }, value);
    }
    out
}

fn is_event_line(line: &str) -> bool {
    let b = line.as_bytes();
    b.len() >= 2 && matches!(b[0], b'S' | b'A' | b'T' | b'D' | b'E') && b[1] == b' '
}

fn push(out: &mut Vec<Event>, kind: char, value: String) {
    if kind == 'T'
        && let Some(('T', last)) = out.last_mut()
    {
        last.push_str(&value);
        return;
    }
    out.push((kind, value));
}

/// `TikaNodeFilter`'s events over the Rust document.
fn rust_events(document: &Document) -> Vec<Event> {
    let mut out: Vec<Event> = Vec::new();
    let cell = std::cell::RefCell::new(&mut out);
    document
        .traverse::<()>(
            &mut |d, id| {
                let mut out = cell.borrow_mut();
                match &d.node(id).kind {
                    NodeKind::Text(t) => {
                        if !t.is_empty() {
                            push(&mut out, 'T', t.clone());
                        }
                        return Ok(true);
                    }
                    NodeKind::Comment(c) if c.starts_with("[CDATA[") => {
                        let end = if c.ends_with("]]") {
                            c.len() - 2
                        } else {
                            c.len()
                        };
                        if end > 7 {
                            push(&mut out, 'T', c[7..end].to_string());
                        }
                        return Ok(false);
                    }
                    _ => {}
                }
                push(&mut out, 'S', d.node_name(id));
                for (k, v) in d.attributes(id) {
                    push(&mut out, 'A', format!("{k}={v}"));
                }
                Ok(true)
            },
            &mut |d, id| {
                if !matches!(d.node(id).kind, NodeKind::Text(_)) {
                    push(&mut cell.borrow_mut(), 'E', d.node_name(id));
                }
                Ok(())
            },
        )
        .unwrap();
    out
}

fn render(events: &[Event]) -> String {
    events
        .iter()
        .map(|(k, v)| format!("{k} {v:?}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// CR LF and CR as LF, in text and attribute values.
fn without_cr(events: &[Event]) -> Vec<Event> {
    events
        .iter()
        .map(|(k, v)| (*k, v.replace("\r\n", "\n").replace('\r', "\n")))
        .collect()
}

#[test]
fn events_match_jsoup() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/java_jsoup_events.tsv"
    );
    let probe = std::fs::read_to_string(path).unwrap();
    let mut cr_only = Vec::new();
    let mut other = Vec::new();
    let mut total = 0;
    for line in probe.split('\n').filter(|l| !l.is_empty()) {
        let f: Vec<&str> = line.split('\t').collect();
        let (name, input, events) = (f[0], unescape(f[1]), unescape(f[2]));
        total += 1;
        let expected = parse_events(&events);
        let actual = rust_events(&dom::parse(&input));
        if actual == expected {
            continue;
        }
        let first = expected
            .iter()
            .zip(&actual)
            .position(|(a, b)| a != b)
            .unwrap_or(expected.len().min(actual.len()));
        let report = format!(
            "{name}: input={:?}\n  java:\n{}\n  rust:\n{}",
            input.chars().take(400).collect::<String>(),
            render(&expected[first.saturating_sub(3)..(first + 4).min(expected.len())]),
            render(&actual[first.saturating_sub(3)..(first + 4).min(actual.len())]),
        );
        if without_cr(&expected) == without_cr(&actual) {
            cr_only.push(report);
        } else {
            other.push(report);
        }
    }
    assert_eq!(3027, total);
    if std::env::var_os("SHOW_MISMATCHES").is_some() {
        for m in other.iter().chain(&cr_only) {
            println!("{m}\n");
        }
    }
    assert_eq!(
        (CR_ONLY, OTHER),
        (cr_only.len(), other.len()),
        "(CR-only, other) mismatches; first others:\n{}",
        other
            .iter()
            .take(4)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n\n")
    );
}
