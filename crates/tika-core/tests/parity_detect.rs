// SPDX-License-Identifier: Apache-2.0

//! Parity: `MimeTypes.detect` against the Java detection goldens
//! (`mimetypes` and `mimetypes+name` columns of every corpus), run as
//! `GoldenGen detect` does: from the file's bytes, with the file name as
//! the resource name for the second column.

use tika_core::detect::Detector;
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, tika_core_properties};
use tika_core::mime::MimeTypes;
use tika_core::parser::ParseContext;

/// Known mismatches: `(corpus, path, named)` with a reason. `named` is
/// whether the row's resource-name column differs.
const RATCHET: &[(&str, &str, bool)] = &[];

fn run(bytes: &[u8], name: Option<&str>) -> String {
    let mut metadata = Metadata::new();
    if let Some(name) = name {
        metadata.set(&tika_core_properties::RESOURCE_NAME_KEY, name);
    }
    let mut tis = TikaInputStream::from_bytes(bytes.to_vec());
    match MimeTypes::get_default_mime_types().detect(
        Some(&mut tis),
        &mut metadata,
        &ParseContext::new(),
    ) {
        Ok(t) => t.to_string(),
        Err(e) => format!("ERROR:{e}"),
    }
}

#[test]
fn mime_types_detection_matches_java() {
    let mut rows = Vec::new();
    for id in tika_golden::corpus_ids() {
        let Some(c) = tika_golden::corpus(&id) else {
            return;
        };
        for row in c.detect_rows() {
            let Ok(bytes) = std::fs::read(c.input(&row.path)) else {
                continue;
            };
            let name = row.path.rsplit('/').next().unwrap();
            let pending = |named: bool| {
                RATCHET
                    .iter()
                    .any(|r| r.0 == id && r.1 == row.path && r.2 == named)
            };
            if !pending(false) {
                rows.push((
                    format!("{id}/{}", row.path),
                    row.mimetypes.clone(),
                    run(&bytes, None),
                ));
            }
            if !pending(true) {
                rows.push((
                    format!("{id}/{} (named)", row.path),
                    row.mimetypes_named.clone(),
                    run(&bytes, Some(name)),
                ));
            }
        }
    }
    let report = tika_golden::mismatch_report(
        "MimeTypes.detect",
        rows.iter()
            .map(|(p, e, a)| (p.as_str(), e.as_str(), a.clone())),
        200,
    );
    assert!(report.is_none(), "{}", report.unwrap());
    eprintln!("checked {} detections", rows.len());
}
