// SPDX-License-Identifier: Apache-2.0

//! `MojibusterEncodingDetector.detect(bytes, metadata)` against Tika 4 on
//! JDK 21 (`fixtures/java_detector_probe.tsv`, from
//! `tools/mojibuster/DetectorProbe.java`): every result's charset, label,
//! confidence bits and type, in order.

mod common;

use common::*;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties};
use tika_encoding_detector_mojibuster::MojibusterEncodingDetector;

const PROBE: &str = include_str!("fixtures/java_detector_probe.tsv");

/// Inputs (hex) whose results differ from Java's, with why. A new mismatch
/// is a bug.
const MISMATCHES: &[(&str, &str)] = &[(
    "F1E9D9FED9FEDCE2EEDC3F3F3F3F3F3FA3AC3FEAF3EDAE3F3FDFED3F3FA1A3EECFE3C0F0AFECA3CFA3FCA5A1A320",
    "x-EUC-TW has no decoder in tika-core, so CjkDecodeValidator fails every \
     byte and vetoes the model's x-EUC-TW pick",
)];

fn metadata(ct: &str) -> Option<Metadata> {
    if ct == "-" {
        return None;
    }
    let mut m = Metadata::new();
    if let Some(rest) = ct.strip_prefix("magic:") {
        let (magic, header) = rest.split_once('|').unwrap();
        m.set(&tika_core_properties::CONTENT_TYPE_MAGIC_DETECTED, magic);
        m.set(&http_headers::CONTENT_TYPE, header);
    } else {
        m.set(&http_headers::CONTENT_TYPE, ct);
    }
    Some(m)
}

#[test]
fn detector_matches_java() {
    let det = MojibusterEncodingDetector::new().unwrap();
    let mut mismatches = Vec::new();
    let mut n = 0;
    for line in PROBE.lines().filter(|l| l.starts_with("detect\t")) {
        let f: Vec<&str> = line.split('\t').collect();
        let input = unhex(f[2]);
        let want = f.get(3).copied().unwrap_or("");
        let m = metadata(f[1]);
        let got = det
            .detect_probe(Some(&input), m.as_ref())
            .iter()
            .map(|r| {
                format!(
                    "{}/{}/{:08X}/{}",
                    r.get_charset().name(),
                    r.get_label(),
                    r.get_confidence().to_bits(),
                    r.get_result_type()
                )
            })
            .collect::<Vec<_>>()
            .join(" ");
        if got != want && !MISMATCHES.iter().any(|(hex, _)| *hex == f[2]) {
            let short = if f[2].len() > 160 { &f[2][..160] } else { f[2] };
            mismatches.push(format!("{} {short}\n  java {want}\n  rust {got}", f[1]));
        }
        if got == want && MISMATCHES.iter().any(|(hex, _)| *hex == f[2]) {
            mismatches.push(format!("now matches, drop from MISMATCHES: {}", f[2]));
        }
        n += 1;
    }
    assert_eq!(2679, n);
    assert!(
        mismatches.is_empty(),
        "{} mismatches:\n{}",
        mismatches.len(),
        mismatches[..mismatches.len().min(15)].join("\n")
    );
}
