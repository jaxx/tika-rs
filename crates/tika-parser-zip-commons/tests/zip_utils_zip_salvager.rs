// SPDX-License-Identifier: Apache-2.0

//! Port of `ZipSalvagerTest`.

use std::collections::HashSet;
use std::io::Read;
use std::path::PathBuf;

use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_parser_zip_commons::zip_utils::zip_salvager;

fn list_salvaged_temp_files() -> HashSet<PathBuf> {
    std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("tika-salvaged-") && n.ends_with(".zip"))
        })
        .collect()
}

// Java: ZipSalvagerTest#testFailedSalvageDoesNotOrphanTempFile
#[test]
fn test_failed_salvage_does_not_orphan_temp_file() {
    let before = list_salvaged_temp_files();
    let corrupt = b"PK not really a zip".to_vec();
    {
        let mut tis = TikaInputStream::get(tika_core::java::io::ByteArrayInputStream::new(corrupt));
        // an already-advanced stream can be neither spooled nor rewound, so
        // the direct open and the salvage both fail
        let mut one = [0u8; 1];
        assert_eq!(1, tis.read(&mut one).unwrap());
        // salvage is best effort; the assertion is on the temp file
        if let Ok(z) = zip_salvager::try_to_open_zip_file(&mut tis, &mut Metadata::new()) {
            assert!(z.is_none());
        }
    }
    // other tests may salvage concurrently: only this one's file matters,
    // and it would be new
    let after = list_salvaged_temp_files();
    assert!(
        after.difference(&before).all(|p| !p.exists()),
        "salvage temp file was orphaned"
    );
}
