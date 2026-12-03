// SPDX-License-Identifier: Apache-2.0

//! Parity with `java.net.URL` on JDK 21 (`tools/html/UrlProbe.java`,
//! `tests/fixtures/java_url_probe.tsv`): `new URL(spec)`, `new URL(new
//! URL(base), spec)` and `new URL(protocol, host, port, path + spec)`, each
//! as `toExternalForm()` or `!` for `MalformedURLException`.

use tika_core::java::net::JavaUrl;

/// Pairs with a `jar:` base, which parse as hierarchical URLs here.
const JAR_BASE: usize = 41;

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
            Some(o) => out.push(o),
            None => out.push('\\'),
        }
    }
    out
}

fn show<E>(r: Result<JavaUrl, E>) -> String {
    r.map_or_else(|_| "!".to_string(), |u| u.to_external_form())
}

#[test]
fn urls_match_java() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/java_url_probe.tsv"
    );
    let probe = std::fs::read_to_string(path).unwrap();
    let mut total = 0;
    let mut mismatches = Vec::new();
    for line in probe.lines() {
        let f: Vec<String> = line.split('\t').map(unescape).collect();
        let (base, spec) = (&f[0], &f[1]);
        total += 1;
        let absolute = show(JavaUrl::parse(spec));
        let resolved =
            show(JavaUrl::parse(base).and_then(|b| JavaUrl::parse_with_context(Some(&b), spec)));
        let query = show(JavaUrl::parse(base).and_then(|b| {
            JavaUrl::from_parts(
                b.get_protocol(),
                b.get_host(),
                b.get_port(),
                &format!("{}{spec}", b.get_path()),
            )
        }));
        let actual = [absolute, resolved, query];
        if actual[..] != f[2..5] {
            mismatches.push(format!(
                "{base:?} + {spec:?}\n  java: {:?}\n  rust: {actual:?}",
                &f[2..5]
            ));
        }
    }
    assert_eq!(4357, total);
    // a `jar:` base: the JDK's jar handler parses `!/` paths its own way
    // (not ported; see `porting-status.md`)
    let (jar, other): (Vec<_>, Vec<_>) =
        mismatches.into_iter().partition(|m| m.starts_with("\"jar"));
    assert_eq!(JAR_BASE, jar.len());
    let mismatches = other;
    assert!(
        mismatches.is_empty(),
        "{} mismatches:\n{}",
        mismatches.len(),
        mismatches
            .iter()
            .take(12)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
