// SPDX-License-Identifier: Apache-2.0

//! Port of `AdaptiveProbeTest`.

mod common;

use std::io::Read;

use common::get_bytes;
use tika_core::io::TikaInputStream;
use tika_encoding_detector_mojibuster::adaptive_probe::read;

fn probe(raw: &[u8], content_target: usize, raw_cap: usize) -> Vec<u8> {
    let mut tis = TikaInputStream::from_bytes(raw.to_vec());
    read(&mut tis, content_target, raw_cap).unwrap()
}

// Java: AdaptiveProbeTest#shortPlainTextReadsToEof
#[test]
fn short_plain_text_reads_to_eof() {
    let raw = b"hello world, this is plain text";
    assert_eq!(raw.len(), probe(raw, 16384, 524288).len());
}

// Java: AdaptiveProbeTest#plainTextStopsAtContentTarget
#[test]
fn plain_text_stops_at_content_target() {
    let p = probe(&[b'a'; 200_000], 16384, 524288);
    // within one chunk past the target
    assert!(
        (16384..=32768).contains(&p.len()),
        "expected ~content target, got {}",
        p.len()
    );
}

// Java: AdaptiveProbeTest#markupHeavyReadsPastFixedWindow
#[test]
fn markup_heavy_reads_past_fixed_window() {
    // ~40 KB of tags with almost no text, then body content
    let mut sb = "<div class=\"x\"></div>".repeat(4000);
    let markup_bytes = sb.len();
    sb.push_str(&"content ".repeat(20000));
    let p = probe(sb.as_bytes(), 16384, 524288);
    assert!(
        p.len() > markup_bytes,
        "should read past the markup block ({markup_bytes}), got {}",
        p.len()
    );
}

// Java: AdaptiveProbeTest#allMarkupBoundedByRawCap
#[test]
fn all_markup_bounded_by_raw_cap() {
    let mut sb = String::new();
    while sb.len() < 300_000 {
        sb.push_str("<a href=\"#\"></a>");
    }
    assert_eq!(65536, probe(sb.as_bytes(), 16384, 65536).len());
}

// Java: AdaptiveProbeTest#utf16NoTagsStopsAtContentTarget
#[test]
fn utf16_no_tags_stops_at_content_target() {
    let raw = get_bytes(&"中".repeat(100_000), "UTF-16LE");
    let p = probe(&raw, 16384, 524288);
    assert!(
        (16384..=32768).contains(&p.len()),
        "no tags -> content==raw -> stop near target, got {}",
        p.len()
    );
}

// Java: AdaptiveProbeTest#streamIsResetAfterProbe
#[test]
fn stream_is_reset_after_probe() {
    let raw = vec![b'z'; 100_000];
    let mut tis = TikaInputStream::from_bytes(raw.clone());
    read(&mut tis, 16384, 524288).unwrap();
    let mut all = Vec::new();
    tis.read_to_end(&mut all).unwrap();
    assert_eq!(raw.len(), all.len());
}

// Java: AdaptiveProbeTest#emptyInputReturnsEmpty
#[test]
fn empty_input_returns_empty() {
    assert!(probe(&[], 16384, 524288).is_empty());
}
