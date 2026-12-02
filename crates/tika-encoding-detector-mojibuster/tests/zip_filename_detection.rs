// SPDX-License-Identifier: Apache-2.0

//! Port of `ZipFilenameDetectionTest`: charset detection of the short byte
//! sequences of ZIP entry names (6-23 bytes, valid in several encodings at
//! once). The Java module's test classpath holds tika-core and Mojibuster,
//! so its `DefaultEncodingDetector` is BOM, metadata, Mojibuster, first
//! match.

mod common;

use common::unhex;
use tika_core::detect::{DefaultEncodingDetector, EncodingDetector, tika_core_encoding_detectors};
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::parser::ParseContext;

// 文章1.txt in Shift-JIS (9 raw bytes from a real zip entry)
const SJIS_RAW: &str = "95b68fcd312e747874";
// 文章2.txt in Shift-JIS (same but '2' instead of '1')
const SJIS_RAW2: &str = "95b68fcd322e747874";
// 审计压缩包文件检索测试/ in GBK (23 bytes from gbk.zip)
const GBK_RAW: &str = "c9f3bcc6d1b9cbf5b0fccec4bcfebceccbf7b2e2cad42f";

fn default_detector() -> DefaultEncodingDetector {
    let mut detectors = tika_core_encoding_detectors();
    detectors.extend(tika_encoding_detector_mojibuster::encoding_detectors());
    DefaultEncodingDetector::with_detectors(detectors, &[])
}

// Java: ZipFilenameDetectionTest#fullPipelineDetectsBothSjisEntries
/// Two entries differing only in byte 5, through one ParseContext, as
/// ZipParser iterates them.
#[test]
fn full_pipeline_detects_both_sjis_entries() {
    let detector = default_detector();
    let mut parent_meta = Metadata::new();
    let mut outer_context = ParseContext::new();
    for (raw, label) in [(SJIS_RAW, "文章1.txt"), (SJIS_RAW2, "文章2.txt")] {
        let mut tis = TikaInputStream::from_bytes(unhex(raw));
        let results = detector
            .detect(Some(&mut tis), &mut parent_meta, &mut outer_context)
            .unwrap();
        let charset = results
            .first()
            .map_or("(empty)", |r| r.get_charset().name());
        assert_eq!(
            "Shift_JIS", charset,
            "{label} should be detected as Shift_JIS, got: {charset}"
        );
    }
}

// Java: ZipFilenameDetectionTest#fullPipelineDetectsGbkEntry
#[test]
fn full_pipeline_detects_gbk_entry() {
    let detector = default_detector();
    let mut tis = TikaInputStream::from_bytes(unhex(GBK_RAW));
    let results = detector
        .detect(
            Some(&mut tis),
            &mut Metadata::new(),
            &mut ParseContext::new(),
        )
        .unwrap();
    let charset = results
        .first()
        .map_or("(empty)", |r| r.get_charset().name());
    assert!(
        charset.starts_with("GB"),
        "GBK entry should be detected as GB18030/GBK, got: {charset}"
    );
}
