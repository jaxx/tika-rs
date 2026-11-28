// SPDX-License-Identifier: Apache-2.0

//! `java::locale::Locale` against JDK 21 (`tests/fixtures/locale/jdk21.tsv`,
//! from `tools/locale/Loc.java`): parsing, building, printing and
//! comparing language tags.

use tika_core::java::locale::{Locale, LocaleBuilder};

fn show(l: &Locale) -> String {
    let keys: Vec<String> = l.get_extension_keys().iter().map(char::to_string).collect();
    format!(
        "{} | {},{},{},{},[{}]",
        l.to_language_tag(),
        l.get_language(),
        l.get_script(),
        l.get_country(),
        l.get_variant(),
        keys.join(", ")
    )
}

fn arg(s: &str) -> Option<&str> {
    if s == "null" { None } else { Some(s) }
}

#[test]
fn matches_jdk21() {
    let table = include_str!("fixtures/locale/jdk21.tsv");
    let mut checked = 0;
    for line in table.lines() {
        let cols: Vec<&str> = line.split('\t').collect();
        match cols[0] {
            "tag" => {
                assert_eq!(
                    cols[2],
                    show(&Locale::for_language_tag(cols[1])),
                    "tag {:?}",
                    cols[1]
                );
            }
            "build" => {
                let mut b = LocaleBuilder::new();
                let built = b
                    .set_language(arg(cols[1]))
                    .and_then(|b| b.set_script(arg(cols[2])))
                    .and_then(|b| b.set_region(arg(cols[3])))
                    .map(|b| show(&b.build()));
                let actual = match built {
                    Ok(s) => s,
                    Err(e) => format!("EXC IllformedLocaleException: {e}"),
                };
                assert_eq!(cols[4], actual, "build {:?}", &cols[1..4]);
            }
            "eq" => {
                let equal = Locale::for_language_tag(cols[1]) == Locale::for_language_tag(cols[2]);
                assert_eq!(cols[3] == "true", equal, "eq {:?} {:?}", cols[1], cols[2]);
            }
            other => panic!("unknown row {other}"),
        }
        checked += 1;
    }
    assert_eq!(81, checked);
}
