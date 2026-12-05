// SPDX-License-Identifier: Apache-2.0

//! Parity: tika-app's `DefaultDetector` (`TikaLoader.loadDetectors()`)
//! against the `default` column of every corpus's detection golden, run as
//! `GoldenGen detect` does: from the file's bytes, the file name as the
//! resource name.

use tika_core::detect::{DefaultDetector, Detector};
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, tika_core_properties};
use tika_core::parser::ParseContext;

const BPLIST: &str = "BPListDetector (tika-parser-apple-module) not ported";
const IWORK: &str =
    "IWorkDetector, a zip container detector (tika-parser-apple-module), not ported";
const OPC: &str =
    "OPCPackageDetector, a zip container detector (tika-parser-microsoft-module), not ported";
const POIFS: &str = "POIFSContainerDetector (tika-parser-microsoft-module) not ported";
const MISC_OLE: &str = "MiscOLEDetector (tika-parser-miscoffice-module) not ported";
const MATROSKA: &str = "MatroskaDetector (tika-parser-audiovideo-module) not ported";
const OGG: &str = "OggDetector (tika-parser-audiovideo-module) not ported";
const COMIC: &str = "ComicBookDetector (tika-parser-pkg-module) not ported";
const GZIP: &str = "GZipSpecializationDetector (tika-parser-pkg-module) not ported";

/// Known mismatches, `corpus/path` and why: each needs a detector of a
/// module not ported yet.
const RATCHET: &[(&str, &str)] = &[
    ("tika-parser-apple-module/testBPList.bplist", BPLIST),
    ("tika-parser-apple-module/testKeynote2013.detect", IWORK),
    ("tika-parser-apple-module/testKeynote2013.key", IWORK),
    ("tika-parser-apple-module/testKeynote2018.key", IWORK),
    ("tika-parser-apple-module/testNumbers2013.numbers", IWORK),
    ("tika-parser-apple-module/testPages2013.pages", IWORK),
    ("tika-parser-apple-module/testWEBARCHIVE.webarchive", BPLIST),
    ("tika-parser-audiovideo-module/sample-webm.noext", MATROSKA),
    ("tika-parser-cad-module/testDGN8.dgn", POIFS),
    (
        "tika-parser-microsoft-module/casing/protected_normal_case.docx",
        POIFS,
    ),
    (
        "tika-parser-microsoft-module/casing/protected_upper_case.docx",
        POIFS,
    ),
    ("tika-parser-microsoft-module/protect.xlsx", POIFS),
    ("tika-parser-microsoft-module/protectedFile.xlsx", POIFS),
    (
        "tika-parser-microsoft-module/testEXCEL_protected_passtika.xlsx",
        POIFS,
    ),
    (
        "tika-parser-microsoft-module/testEXCEL_protected_passtika_2.xlsx",
        POIFS,
    ),
    ("tika-parser-microsoft-module/testPPT.thmx", OPC),
    (
        "tika-parser-microsoft-module/testPPT_protected_passtika.pptx",
        POIFS,
    ),
    (
        "tika-parser-microsoft-module/testWORD_protected_drm.doc",
        POIFS,
    ),
    (
        "tika-parser-microsoft-module/testWORD_protected_passtika.docx",
        POIFS,
    ),
    (
        "tika-parser-miscoffice-module/testHWP-v5-dist.hwp",
        MISC_OLE,
    ),
    ("tika-parser-miscoffice-module/testHWP-v5b.hwp", MISC_OLE),
    ("tika-parser-miscoffice-module/testHWP_5.0.hwp", MISC_OLE),
    ("tika-parser-miscoffice-module/testQUATTRO.qpw", MISC_OLE),
    ("tika-parser-miscoffice-module/testQUATTRO.wb3", MISC_OLE),
    ("tika-parser-pkg-module/testComicBook.cbr", COMIC),
    ("tika-parser-webarchive-module/cc.warc.gz", GZIP),
    ("tika-parser-webarchive-module/example.arc.gz", GZIP),
    ("tika-parser-webarchive-module/gzip_extra_sl.warc.gz", GZIP),
    (
        "tika-parser-webarchive-module/testWARC_multiple.warc.gz",
        GZIP,
    ),
    ("tika-parsers-standard-integration-tests/testFLAC.oga", OGG),
    (
        "tika-parsers-standard-integration-tests/testMemgraph.memgraph",
        BPLIST,
    ),
];

fn run(detector: &DefaultDetector, bytes: &[u8], name: &str) -> String {
    let mut metadata = Metadata::new();
    metadata.set(&tika_core_properties::RESOURCE_NAME_KEY, name);
    let mut tis = TikaInputStream::from_bytes(bytes.to_vec());
    match detector.detect(Some(&mut tis), &mut metadata, &ParseContext::new()) {
        Ok(t) => t.to_string(),
        Err(e) => format!("ERROR:{e}"),
    }
}

#[test]
fn default_detector_matches_java() {
    let detector = DefaultDetector::with_detectors(None, tika_cli::default_detectors(), &[]);
    let mut rows = Vec::new();
    let mut ratcheted_matches = Vec::new();
    for id in tika_golden::corpus_ids() {
        let Some(c) = tika_golden::corpus(&id) else {
            return;
        };
        for row in c.detect_rows() {
            let Ok(bytes) = std::fs::read(c.input(&row.path)) else {
                continue;
            };
            let key = format!("{id}/{}", row.path);
            let name = row.path.rsplit('/').next().unwrap();
            let actual = run(&detector, &bytes, name);
            if RATCHET.iter().any(|(p, _)| *p == key) {
                if actual == row.default {
                    ratcheted_matches.push(key);
                }
                continue;
            }
            rows.push((key, row.default.clone(), actual));
        }
    }
    let report = tika_golden::mismatch_report(
        "DefaultDetector.detect",
        rows.iter()
            .map(|(p, e, a)| (p.as_str(), e.as_str(), a.clone())),
        200,
    );
    assert!(report.is_none(), "{}", report.unwrap());
    assert!(
        ratcheted_matches.is_empty(),
        "now match Java, remove from RATCHET: {ratcheted_matches:?}"
    );
    eprintln!("checked {} detections", rows.len());
}
