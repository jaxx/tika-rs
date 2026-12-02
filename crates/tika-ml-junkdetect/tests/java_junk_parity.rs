// SPDX-License-Identifier: Apache-2.0

//! tika-ml-junkdetect against Tika 4 on JDK 21
//! (`fixtures/java_junk_probe.tsv`, from `tools/junkdetect/JunkProbe.java`)
//! on the inputs of Mojibuster's detector probe:
//! - `chain`: BOM, metadata, Mojibuster and the junk filter in a
//!   `CompositeEncodingDetector`: every result and the metadata it set;
//! - `score`: the cleaned decode under a charset (its SHA-256), and the
//!   bundled model's pointwise score and pair value, bit for bit;
//! - `pair`: the pairwise logit (bits) and difference of two decodes.

mod common;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use common::{bundled, decode, unhex};
use sha2::{Digest, Sha256};
use tika_core::detect::{
    BomDetector, CompositeEncodingDetector, EncodingDetector, MetadataCharsetDetector,
};
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties};
use tika_core::parser::ParseContext;
use tika_encoding_detector_mojibuster::MojibusterEncodingDetector;
use tika_ml_junkdetect::JunkFilterEncodingDetector;
use tika_ml_junkdetect::html_content_cleaner::clean;

const PROBE: &str = include_str!("fixtures/java_junk_probe.tsv");

/// `chain` results that differ from Java's: every one involves `x-EUC-TW`,
/// which has no decoder in tika-core (so Mojibuster's validator vetoes it,
/// or the filter cannot decode it and abstains). A new mismatch is a bug.
const EUC_TW_CHAIN_MISMATCHES: usize = 6;

/// `score` lines whose cleaned decode differs from Java's: the multi-byte
/// CJK charsets decode with `encoding_rs`, which takes a different number
/// of bytes for a malformed sequence than the JDK's `DoubleByte` decoders
/// (the recorded decoder deviation). Where the decode matches, the model
/// must match bit for bit.
const CJK_DECODE_MISMATCHES: usize = 424;

/// The charsets tika-core decodes with `encoding_rs`, of those the probe
/// uses.
const WHATWG_DECODED: [&str; 5] = ["EUC-JP", "Big5", "Shift_JIS", "x-windows-949", "GB18030"];

fn metadata(ct: &str) -> Metadata {
    let mut m = Metadata::new();
    if let Some(rest) = ct.strip_prefix("magic:") {
        let (magic, header) = rest.split_once('|').unwrap();
        m.set(&tika_core_properties::CONTENT_TYPE_MAGIC_DETECTED, magic);
        m.set(&http_headers::CONTENT_TYPE, header);
    } else if ct != "-" {
        m.set(&http_headers::CONTENT_TYPE, ct);
    }
    m
}

fn bits(d: f64) -> String {
    format!("{:x}", d.to_bits())
}

fn short(s: &str) -> &str {
    &s[..s.len().min(120)]
}

fn report(mismatches: &[String]) {
    assert!(
        mismatches.is_empty(),
        "{} mismatches:\n{}",
        mismatches.len(),
        mismatches[..mismatches.len().min(10)].join("\n")
    );
}

#[test]
fn chain_matches_java() {
    let chain = CompositeEncodingDetector::new(vec![
        Arc::new(BomDetector),
        Arc::new(MetadataCharsetDetector),
        Arc::new(MojibusterEncodingDetector::new().unwrap()),
        Arc::new(JunkFilterEncodingDetector::with_model(Some(bundled()))),
    ]);
    let mut mismatches = Vec::new();
    let (mut n, mut euc_tw) = (0, 0);
    for line in PROBE.lines().filter(|l| l.starts_with("chain\t")) {
        let f: Vec<&str> = line.split('\t').collect();
        let mut m = metadata(f[1]);
        let mut tis = TikaInputStream::from_bytes(unhex(f[2]));
        let results = chain
            .detect(Some(&mut tis), &mut m, &mut ParseContext::new())
            .unwrap();
        let mut got = results
            .iter()
            .map(|r| {
                format!(
                    "{}/{}/{:x}/{}",
                    r.get_charset().name(),
                    r.get_label(),
                    r.get_confidence().to_bits(),
                    r.get_result_type()
                )
            })
            .collect::<Vec<_>>()
            .join(" ");
        let mut names: Vec<&str> = m.names().collect();
        names.sort_unstable();
        got.push('\t');
        got.push_str(
            &names
                .iter()
                .map(|&n| format!("{n}={}", m.get_values(n).join("|")))
                .collect::<Vec<_>>()
                .join(";"),
        );
        let want = format!("{}\t{}", f[3], f[4]);
        if got != want {
            if want.contains("x-EUC-TW") || got.contains("x-EUC-TW") {
                euc_tw += 1;
            } else {
                mismatches.push(format!(
                    "{} {}\n  java {want}\n  rust {got}",
                    f[1],
                    short(f[2])
                ));
            }
        }
        n += 1;
    }
    assert_eq!(2679, n);
    report(&mismatches);
    assert_eq!(EUC_TW_CHAIN_MISMATCHES, euc_tw, "update the ratchet");
}

#[test]
fn model_matches_java() {
    let model = bundled();
    let inputs: Vec<Vec<u8>> = PROBE
        .lines()
        .filter(|l| l.starts_with("chain\t"))
        .map(|l| unhex(l.split('\t').nth(2).unwrap()))
        .collect();
    let mut texts: HashMap<(usize, String), String> = HashMap::new();
    let mut text = |i: usize, cs: &str| -> String {
        texts
            .entry((i, cs.to_string()))
            .or_insert_with(|| clean(&decode(&inputs[i], cs)))
            .clone()
    };
    // the decodes that differ from Java's
    let mut bad_decodes: HashSet<(usize, String)> = HashSet::new();
    let mut mismatches = Vec::new();
    let (mut scores, mut pairs) = (0, 0);
    for line in PROBE.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        match f[0] {
            "score" => {
                let (i, cs): (usize, &str) = (f[1].parse().unwrap(), f[2]);
                let t = text(i, cs);
                let sha: String = Sha256::digest(t.as_bytes())
                    .iter()
                    .take(8)
                    .map(|b| format!("{b:02X}"))
                    .collect();
                if sha != f[3] {
                    if !WHATWG_DECODED.contains(&cs) {
                        mismatches.push(format!("decode {i} {cs} differs"));
                    }
                    bad_decodes.insert((i, cs.to_string()));
                    scores += 1;
                    continue;
                }
                let s = model.score(&t);
                let got = [
                    bits(s.get_logit()),
                    bits(s.get_window_min()),
                    bits(s.get_window_frac_below0()),
                    bits(s.get_coverage()),
                    s.get_dominant_script()
                        .map_or("-".to_string(), |s| s.name().to_string()),
                    bits(model.pair_value(&t)),
                ]
                .join("\t");
                let want = f[4..].join("\t");
                if got != want {
                    mismatches.push(format!("score {i} {cs}\n  java {want}\n  rust {got}"));
                }
                scores += 1;
            }
            "pair" => {
                let (i, a, b): (usize, &str, &str) = (f[1].parse().unwrap(), f[2], f[3]);
                pairs += 1;
                if bad_decodes.contains(&(i, a.to_string()))
                    || bad_decodes.contains(&(i, b.to_string()))
                {
                    continue;
                }
                let (ta, tb) = (text(i, a), text(i, b));
                let got = format!(
                    "{}\t{}",
                    bits(model.pairwise_logit(&ta, &tb)),
                    model.pairwise_difference(&ta, &tb)
                );
                let want = f[4..].join("\t");
                if got != want {
                    mismatches.push(format!("pair {i} {a} {b}\n  java {want}\n  rust {got}"));
                }
            }
            _ => {}
        }
    }
    assert_eq!((3 * 2679, 2 * 2679), (scores, pairs));
    report(&mismatches);
    assert_eq!(
        CJK_DECODE_MISMATCHES,
        bad_decodes.len(),
        "update the ratchet"
    );
}
