// SPDX-License-Identifier: Apache-2.0

//! The ISO-2022-KR and ISO-2022-CN decoders against the JDK 21's
//! (`fixtures/java_iso2022_decode.tsv`, from
//! `tools/mojibuster/Iso2022Probe.java`): real text the JDK encoded, and
//! random runs of escapes, shifts and bytes.

use tika_core::java::nio::charset::Charset;

const PROBE: &str = include_str!("fixtures/java_iso2022_decode.tsv");

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

#[test]
fn iso2022_decodes_match_java() {
    let mut mismatches = Vec::new();
    let mut n = 0;
    for line in PROBE.lines().filter(|l| l.starts_with("decode\t")) {
        let f: Vec<&str> = line.split('\t').collect();
        let cs = Charset::for_name(f[1]).unwrap();
        let got: String = cs
            .decode(&unhex(f[2]))
            .expect("a decoder")
            .encode_utf16()
            .map(|u| format!("{u:04X}"))
            .collect();
        let want = f.get(3).copied().unwrap_or("");
        if got != want {
            mismatches.push(format!("{} {}\n  java {want}\n  rust {got}", f[1], f[2]));
        }
        n += 1;
    }
    assert_eq!(636, n);
    assert!(
        mismatches.is_empty(),
        "{} mismatches:\n{}",
        mismatches.len(),
        mismatches[..mismatches.len().min(12)].join("\n")
    );
}
