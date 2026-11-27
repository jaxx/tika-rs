// SPDX-License-Identifier: Apache-2.0

//! `java::util::JavaHashMap` iteration order against `java.util.HashMap`
//! on JDK 21 (`fixtures/java_hash_order.tsv`, generated in Docker: each key
//! put is followed by `\u{1}`; `\u{2}` before a key marks a `clear()`;
//! then Java's `keySet()` order, in the same format).

use tika_core::java::util::JavaHashMap;

/// The `\u{1}`-terminated keys of `s`.
fn keys(s: &str) -> Vec<&str> {
    let mut v: Vec<&str> = s.split('\u{1}').collect();
    v.pop();
    v
}

#[test]
fn iteration_order_matches_java() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/java_hash_order.tsv"
    );
    let text = std::fs::read_to_string(path).unwrap();
    let mut rows = 0;
    for line in text.lines() {
        let (input, expected) = line.split_once('\t').unwrap();
        let mut m = JavaHashMap::new();
        for token in keys(input) {
            let key = match token.strip_prefix('\u{2}') {
                Some(k) => {
                    m.clear();
                    k
                }
                None => token,
            };
            m.put(key, ());
        }
        let ours: Vec<&str> = m.iter().map(|(k, _)| k).collect();
        assert_eq!(keys(expected), ours, "{input:?}");
        rows += 1;
    }
    assert_eq!(12, rows);
}
