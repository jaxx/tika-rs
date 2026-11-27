// SPDX-License-Identifier: Apache-2.0

//! Parity: every `tk:` key Java emits in the rmeta goldens is a registered
//! built-in `Property` here (guards the key strings in tika_core_properties).

use tika_core::metadata::Property;

/// Keys built at runtime under a fixed prefix, not declared as constants.
const DYNAMIC_PREFIXES: &[&str] = &["tk:digest:"];

#[test]
fn golden_tk_keys_are_registered_properties() {
    let mut checked = 0;
    let mut missing = Vec::new();
    for id in tika_golden::corpus_ids() {
        let Some(c) = tika_golden::corpus(&id) else {
            return;
        };
        let rmeta_dir = c.golden_dir.join("rmeta");
        let Ok(entries) = walk(&rmeta_dir) else {
            continue;
        };
        for json in entries {
            let text = std::fs::read_to_string(&json).unwrap();
            let list: Vec<serde_json::Map<String, serde_json::Value>> =
                serde_json::from_str(&text).unwrap();
            for key in list.iter().flat_map(|m| m.keys()) {
                if !key.starts_with("tk:") || DYNAMIC_PREFIXES.iter().any(|p| key.starts_with(p)) {
                    continue;
                }
                checked += 1;
                if Property::get(key).is_none() && !missing.contains(key) {
                    missing.push(key.clone());
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "tk: keys in Java goldens with no registered Property: {missing:?}"
    );
    eprintln!("checked {checked} tk: keys");
}

fn walk(dir: &std::path::Path) -> std::io::Result<Vec<std::path::PathBuf>> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir)? {
        let p = e?.path();
        if p.is_dir() {
            out.extend(walk(&p)?);
        } else if p.extension().is_some_and(|x| x == "json") {
            out.push(p);
        }
    }
    Ok(out)
}
