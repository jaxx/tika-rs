// SPDX-License-Identifier: Apache-2.0

//! Port of `JunkFilterCandidatesTest`: `candidates` reports what `detect`
//! acts on.

mod common;

use common::{bundled, context_with, cs, er, get_bytes};
use tika_core::detect::{EncodingDetector, EncodingDetectorContext, EncodingResult, ResultType};
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_encoding_detector_mojibuster::{adaptive_probe, evidence_probe};
use tika_ml_junkdetect::{Candidates, JunkFilterEncodingDetector, Rule};

fn r(name: &str, ty: ResultType) -> EncodingResult {
    er(name, 0.9, ty)
}

fn context(results: Vec<EncodingResult>) -> EncodingDetectorContext {
    let mut ctx = EncodingDetectorContext::new();
    ctx.add_result(results, "stub");
    ctx
}

fn candidates(bytes: &[u8], ctx: &mut EncodingDetectorContext) -> Option<Candidates> {
    let filter = JunkFilterEncodingDetector::with_model(None);
    let mut tis = TikaInputStream::from_bytes(bytes.to_vec());
    filter.candidates(Some(&mut tis), ctx).unwrap()
}

// Java: JunkFilterCandidatesTest#modelArbitratesDifferingDecodes
#[test]
fn model_arbitrates_differing_decodes() {
    let b = "café résumé".as_bytes();
    let c = candidates(
        b,
        &mut context(vec![
            r("UTF-8", ResultType::Structural),
            r("windows-1252", ResultType::Declarative),
        ]),
    )
    .unwrap();
    assert_eq!(Rule::Model, c.get_rule());
    assert_eq!(
        &[cs("UTF-8"), cs("windows-1252")][..],
        c.get_band_charsets()
    );
    assert_eq!("café résumé", c.get_texts()[&cs("UTF-8")]);
    assert_eq!("cafÃ© rÃ©sumÃ©", c.get_texts()[&cs("windows-1252")]);
    assert_eq!(Some(cs("UTF-8")), c.get_structural());
    assert_eq!(Some(cs("windows-1252")), c.get_declared());
    assert_eq!(None, c.get_rule_charset());
}

// Java: JunkFilterCandidatesTest#declarationWithAnEquivalentDecodeIsTheRule
#[test]
fn declaration_with_an_equivalent_decode_is_the_rule() {
    let b = get_bytes("café", "windows-1252");
    let results = vec![
        r("windows-1252", ResultType::Declarative),
        r("ISO-8859-1", ResultType::Statistical),
    ];
    let c = candidates(&b, &mut context(results.clone())).unwrap();
    assert_eq!(Rule::PreferDeclarative, c.get_rule());
    assert_eq!(Some(cs("windows-1252")), c.get_rule_charset());
    let (ctx, mut pc) = context_with(results);
    let with_model = JunkFilterEncodingDetector::with_model(Some(bundled()));
    let mut tis = TikaInputStream::from_bytes(b);
    let out = with_model
        .detect(Some(&mut tis), &mut Metadata::new(), &mut pc)
        .unwrap();
    assert_eq!(cs("windows-1252"), out[0].get_charset());
    assert_eq!(
        Some("junk-filter-prefer-declarative"),
        ctx.lock().unwrap().get_arbitration_info()
    );
}

// Java: JunkFilterCandidatesTest#identicalAndSingleDecodesAreRules
#[test]
fn identical_and_single_decodes_are_rules() {
    let ascii = b"plain ascii";
    assert_eq!(
        Rule::IdenticalDecodings,
        candidates(
            ascii,
            &mut context(vec![
                r("UTF-8", ResultType::Statistical),
                r("windows-1252", ResultType::Statistical)
            ])
        )
        .unwrap()
        .get_rule()
    );
    assert_eq!(
        Rule::TooFewTexts,
        candidates(
            ascii,
            &mut context(vec![r("UTF-8", ResultType::Statistical)])
        )
        .unwrap()
        .get_rule()
    );
}

// Java: JunkFilterCandidatesTest#probeLosesItsByteOrderMark
#[test]
fn probe_loses_its_byte_order_mark() {
    let b = [0xEF, 0xBB, 0xBF, b'h', b'i', 0xC3, 0xA9];
    let c = candidates(
        &b,
        &mut context(vec![
            r("UTF-8", ResultType::Declarative),
            r("windows-1252", ResultType::Statistical),
        ]),
    )
    .unwrap();
    assert_eq!(4, c.get_probe().len());
    assert_eq!("hié", c.get_texts()[&cs("UTF-8")]);
}

// Java: JunkFilterCandidatesTest#nothingToReportWithoutStreamContextOrBytes
/// The `null` context case does not arise: the Rust signature takes one.
#[test]
fn nothing_to_report_without_stream_context_or_bytes() {
    let filter = JunkFilterEncodingDetector::with_model(None);
    let mut ctx = context(vec![r("UTF-8", ResultType::Statistical)]);
    assert!(filter.candidates(None, &mut ctx).unwrap().is_none());
    assert!(candidates(&[], &mut ctx).is_none());
}

// Java: JunkFilterCandidatesTest#lowConfidenceStatisticalTailIsOutsideTheBand
#[test]
fn low_confidence_statistical_tail_is_outside_the_band() {
    let b = "café".as_bytes();
    let mut ctx = EncodingDetectorContext::new();
    ctx.add_result(
        vec![
            EncodingResult::new(cs("UTF-8"), 0.9),
            EncodingResult::new(cs("windows-1252"), 0.8),
            EncodingResult::new(cs("windows-1250"), 0.2),
        ],
        "stub",
    );
    let c = candidates(b, &mut ctx).unwrap();
    assert_eq!(
        &[cs("UTF-8"), cs("windows-1252")][..],
        c.get_band_charsets()
    );
    assert!(
        c.get_band_charsets()
            .iter()
            .all(|b| c.get_texts().contains_key(b))
    );
}

// Java: JunkFilterCandidatesTest#filterSeesTheEvidenceProbe
/// The filter weighs the same evidence probe as the charset model, not the
/// bare prefix.
#[test]
fn filter_sees_the_evidence_probe() {
    let b = ("x".repeat(40_000) + &" Съешь же ещё этих мягких французских булок".repeat(10))
        .into_bytes();
    let evidence = evidence_probe::read(
        &mut TikaInputStream::from_bytes(b.clone()),
        adaptive_probe::DEFAULT_CONTENT_TARGET,
        adaptive_probe::DEFAULT_RAW_CAP,
    )
    .unwrap();
    let mut ctx = context(vec![
        r("UTF-8", ResultType::Statistical),
        r("windows-1252", ResultType::Statistical),
    ]);
    assert_eq!(evidence, candidates(&b, &mut ctx).unwrap().get_probe());
    assert_eq!(
        evidence,
        *ctx.get_probe_cache()
            .get_kind(
                evidence_probe::KIND,
                adaptive_probe::DEFAULT_CONTENT_TARGET as i32,
                adaptive_probe::DEFAULT_RAW_CAP as i32
            )
            .unwrap()
    );
    assert!(candidates(&b, &mut ctx).unwrap().get_texts()[&cs("UTF-8")].contains("французских"));
}
