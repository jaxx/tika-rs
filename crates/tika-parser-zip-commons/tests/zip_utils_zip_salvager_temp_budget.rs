// SPDX-License-Identifier: Apache-2.0

//! Port of `ZipSalvagerTempBudgetTest`.

use std::io::{Cursor, Write};
use std::sync::{Arc, LazyLock};

use tika_core::error::TikaError;
use tika_core::io::{TempBytesBudget, TikaInputStream};
use tika_core::metadata::Metadata;
use tika_parser_zip_commons::zip_utils::zip_salvager;
use zip::write::{SimpleFileOptions, ZipWriter};

const MB: i64 = 1024 * 1024;

/// 3 MB that does not compress, with the central directory cut off: only
/// salvaging opens it.
static TRUNCATED: LazyLock<Vec<u8>> = LazyLock::new(|| {
    // `new Random(5075).nextBytes`: any incompressible noise does
    let mut state: u64 = 5075;
    let noise: Vec<u8> = (0..MB)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect();
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..3 {
        w.start_file(format!("noise{i}.bin"), SimpleFileOptions::default())
            .unwrap();
        w.write_all(&noise).unwrap();
    }
    let whole = w.finish().unwrap().into_inner();
    whole[..whole.len() - 200].to_vec()
});

fn is_temp_limit(e: &std::io::Error) -> bool {
    matches!(
        TikaError::carried_by(e),
        Some(TikaError::TempLimitReached { .. })
    )
}

// Java: ZipSalvagerTempBudgetTest#testSalvagesWithinBudget
#[test]
fn test_salvages_within_budget() {
    let budget = Arc::new(TempBytesBudget::new(10 * MB));
    {
        let mut tis = TikaInputStream::from_bytes(TRUNCATED.clone());
        tis.set_temp_budget(Some(budget.clone()));
        let zip = zip_salvager::try_to_open_zip_file(&mut tis, &mut Metadata::new()).unwrap();
        assert!(zip.is_some());
        assert!(
            budget.reserved_bytes() >= 3 * MB,
            "salvaged zip not charged"
        );
    }
    assert_eq!(0, budget.reserved_bytes());
}

// Java: ZipSalvagerTempBudgetTest#testSalvageStopsAtBudget
#[test]
fn test_salvage_stops_at_budget() {
    let budget = Arc::new(TempBytesBudget::new(MB));
    {
        let mut tis = TikaInputStream::from_bytes(TRUNCATED.clone());
        tis.set_temp_budget(Some(budget.clone()));
        let err = zip_salvager::try_to_open_zip_file(&mut tis, &mut Metadata::new()).unwrap_err();
        assert!(is_temp_limit(&err), "{err}");
        // the abandoned copy is deleted and no longer counted
        assert_eq!(0, budget.reserved_bytes());
        assert!(budget.is_limit_reached());
    }
    assert_eq!(0, budget.reserved_bytes());
}

// Java: ZipSalvagerTempBudgetTest#testSalvageCopyReportsTheLimit
#[test]
fn test_salvage_copy_reports_the_limit() {
    let budget = Arc::new(TempBytesBudget::new(MB));
    let dir = tika_core::java::io::create_temp_directory("zip-salvager-test").unwrap();
    let salvaged = dir.join("salvaged.zip");
    {
        let mut tis = TikaInputStream::from_bytes(TRUNCATED.clone());
        tis.set_temp_budget(Some(budget.clone()));
        tis.enable_rewind().unwrap();
        let err = zip_salvager::salvage_copy(&mut tis, &salvaged, false).unwrap_err();
        assert!(is_temp_limit(&err), "{err}");
        assert!(std::fs::metadata(&salvaged).unwrap().len() <= MB as u64);
    }
    assert_eq!(0, budget.reserved_bytes());
    let _ = std::fs::remove_dir_all(&dir);
}
