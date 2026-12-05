// SPDX-License-Identifier: Apache-2.0

//! Java: `org.apache.tika.parser.pkg.PackageEmbeddedBudgetTest`. An
//! archive entry's in-memory cache reserves against the shared
//! `CacheMemoryBudget` when it is digested; the reservation must be
//! released when the entry's stream is done with.

mod common;

use std::sync::Arc;

use tika_core::digest::{Digester, DigesterFactory, InputStreamDigester};
use tika_core::io::CacheMemoryBudget;
use tika_core::parser::ParseContext;

fn entry(i: usize) -> Vec<u8> {
    (0..2 * 1024 * 1024)
        .map(|j| b'a' + ((j + i) % 26) as u8)
        .collect()
}

#[derive(Debug)]
struct Md5Factory;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl DigesterFactory for Md5Factory {
    fn build(&self) -> Box<dyn Digester> {
        Box::new(InputStreamDigester::new(
            "MD5",
            "tk:digest:MD5",
            Arc::new(hex),
        ))
    }
}

/// Three entries over the 1 MB StreamCache threshold, so each one
/// reserves budget.
fn build(ext: &str) -> std::path::PathBuf {
    let data: Vec<Vec<u8>> = (0..3).map(entry).collect();
    let names: Vec<String> = (0..3).map(|i| format!("entry-{i}.txt")).collect();
    let entries: Vec<(&str, &[u8])> = names
        .iter()
        .zip(&data)
        .map(|(n, d)| (n.as_str(), d.as_slice()))
        .collect();
    let bytes = match ext {
        "tar" => common::archives::tar(&entries),
        "cpio" => common::archives::cpio(&entries),
        "ar" => common::archives::ar(&entries),
        _ => unreachable!(),
    };
    let archive = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("entries.{ext}"));
    std::fs::write(&archive, bytes).unwrap();
    archive
}

// Java: PackageEmbeddedBudgetTest#budgetIsReleasedAfterEachEntry
#[test]
fn budget_is_released_after_each_entry() {
    for ext in ["tar", "cpio", "ar"] {
        let budget = Arc::new(CacheMemoryBudget::new(64 * 1024 * 1024));
        let mut context = ParseContext::new();
        context.set(Some(Arc::new(Md5Factory) as Arc<dyn DigesterFactory>));
        context.set_arc(Some(Arc::clone(&budget)));
        let metadata_list = common::get_recursive_metadata_path(&build(ext), context);
        assert_eq!(
            4,
            metadata_list.len(),
            "{ext}: container plus three entries"
        );
        for (i, m) in metadata_list.iter().enumerate().skip(1) {
            assert!(m.get("tk:digest:MD5").is_some(), "{ext} entry {i} digested");
        }
        assert_eq!(
            0,
            budget.reserved_bytes(),
            "{ext}: every entry's in-memory cache must return its reservation on close"
        );
    }
}
