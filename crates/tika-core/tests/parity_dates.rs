// SPDX-License-Identifier: Apache-2.0

//! Parity: every value of a DATE-typed property in the Java rmeta goldens is
//! a fixed point of our `TikaDates` storage form, i.e. Java stored exactly
//! what `to_metadata_string` (or the keep-partial variant) produces.

use tika_core::metadata::{Property, ValueType};
use tika_core::utils::tika_dates;

/// Values Java stores without going through the date form: `(golden file
/// suffix, key)`, each with its reason.
const RATCHET: &[(&str, &str)] = &[
    // DcXMLParser's ElementMetadataHandler sets the element text verbatim
    // (`Metadata.set(Property, String)` does not normalise dates)
    ("testXML.xml.json", "dcterms:created"),
];

#[test]
fn golden_date_values_are_canonical() {
    let mut checked = 0;
    let mut mismatches = Vec::new();
    for id in tika_golden::corpus_ids() {
        let Some(c) = tika_golden::corpus(&id) else {
            return;
        };
        let Ok(entries) = std::fs::read_dir(c.golden_dir.join("rmeta")) else {
            continue;
        };
        for e in entries {
            let path = e.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            let list: Vec<serde_json::Map<String, serde_json::Value>> =
                serde_json::from_str(&text).unwrap();
            for (key, value) in list.iter().flatten() {
                let Some(p) = Property::get(key) else {
                    continue;
                };
                if p.primary_property().value_type() != ValueType::Date {
                    continue;
                }
                let values: Vec<&str> = match value {
                    serde_json::Value::String(s) => vec![s.as_str()],
                    serde_json::Value::Array(a) => a.iter().filter_map(|v| v.as_str()).collect(),
                    _ => continue,
                };
                for v in values {
                    checked += 1;
                    let ours = tika_dates::to_metadata_string_keep_partial(v);
                    let file = path.display().to_string();
                    if ours.as_deref() != Some(v)
                        && !RATCHET.iter().any(|(f, k)| file.ends_with(f) && k == key)
                    {
                        mismatches.push(format!("{file}: {key}={v:?} -> {ours:?}"));
                    }
                }
            }
        }
    }
    assert!(mismatches.is_empty(), "{mismatches:#?}");
    eprintln!("checked {checked} date values");
}
